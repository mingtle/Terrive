//! 통신 암호화: UDP 위에 얹는 얇은 보안 계층.
//!
//! 1. 손잡기 (접속마다 한 번)
//!    - 클라이언트 → 서버: ClientHello { 임시 X25519 공개키 } (160바이트로 채워 보낸다:
//!      답장보다 커야 남의 주소를 사칭해 서버로 트래픽을 부풀리는 공격에 쓰이지 않는다)
//!    - 서버 → 클라이언트: ServerHello { 서버 임시 공개키, 서버 신원 공개키, 서명 }
//!      서명은 서버의 고정 신원 키(Ed25519)로 두 임시 공개키를 묶어 한 것이다.
//!      클라이언트는 신원 키가 기억해 둔 것과 같은지 확인한다 (처음이면 기억한다: TOFU).
//!    - 두 임시 키로 공유 비밀을 만들고 HKDF-SHA256으로 방향별 키 두 개와 세션 표를 뽑는다.
//! 2. 데이터: [종류 1][세션 표 4][순번 8][ChaCha20-Poly1305 암호문 + 태그 16]
//!    - 순번은 방향마다 1부터 늘어나며 논스가 된다 (같은 키로 같은 논스를 두 번 쓰지 않는다).
//!    - 머리(종류·표·순번)는 함께 인증된다. 받은 쪽은 최근 64개 창으로 재전송을 막는다.
//!
//! 접속마다 키가 새로 생기므로, 나중에 신원 키가 새어도 지난 대화는 풀 수 없다 (전방 보안).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use hkdf::Hkdf;
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};

use crate::{Conditions, Endpoint, MAX_PACKET};

const CLIENT_HELLO: u8 = 0xA1;
const SERVER_HELLO: u8 = 0xA2;
const DATA: u8 = 0xA3;
const MAGIC: [u8; 4] = *b"TRVS";
const HANDSHAKE_VERSION: u8 = 1;
/// ClientHello는 이 크기로 채운다 (ServerHello보다 크게)
const CLIENT_HELLO_LEN: usize = 160;
const SERVER_HELLO_LEN: usize = 1 + 32 + 32 + 64;
const DATA_HEADER: usize = 1 + 4 + 8;
const TAG_LEN: usize = 16;
/// 암호화로 늘어나는 바이트 수
pub const OVERHEAD: usize = DATA_HEADER + TAG_LEN;
/// 선 위를 지나가는 패킷의 최대 크기
pub const MAX_WIRE: usize = MAX_PACKET + OVERHEAD;
const SIGN_CONTEXT: &[u8] = b"terrive handshake v1";
const KDF_INFO: &[u8] = b"terrive session keys v1";
/// 서버가 동시에 들고 있는 세션 수 한도 (손잡기 남발 대비)
const MAX_SESSIONS: usize = 1024;
/// 이 시간 동안 아무 패킷도 오지 않은 세션은 버린다
const SESSION_IDLE: Duration = Duration::from_secs(60);
/// 손잡기를 다시 보내는 간격 (클라이언트)
const HELLO_RETRY: Duration = Duration::from_millis(400);
/// 손잡기 전에 보낸 패킷을 이만큼까지 모아 두었다가 손잡기 후 보낸다
const MAX_QUEUED: usize = 32;

fn random<const N: usize>() -> std::io::Result<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(b)
}

/// 공개키를 사람이 비교하기 쉬운 짧은 글자로 (앞 8바이트 16진수)
pub fn fingerprint(key: &[u8; 32]) -> String {
    key[..8]
        .chunks(2)
        .map(|c| format!("{:02x}{:02x}", c[0], c[1]))
        .collect::<Vec<_>>()
        .join("-")
}

// ───────── 서버 신원 ─────────

/// 서버의 고정 신원 키 (Ed25519). 파일에 32바이트 씨앗으로 보관한다.
pub struct ServerIdentity {
    signing: SigningKey,
}

impl ServerIdentity {
    pub fn generate() -> std::io::Result<Self> {
        Ok(Self::from_seed(random()?))
    }

    pub fn from_seed(seed: [u8; 32]) -> Self {
        Self {
            signing: SigningKey::from_bytes(&seed),
        }
    }

    pub fn seed(&self) -> [u8; 32] {
        self.signing.to_bytes()
    }

    pub fn public_key(&self) -> [u8; 32] {
        self.signing.verifying_key().to_bytes()
    }
}

// ───────── 세션 ─────────

struct Keys {
    tag: u32,
    send: ChaCha20Poly1305,
    recv: ChaCha20Poly1305,
}

fn derive(shared: &[u8; 32], client_pub: &[u8; 32], server_pub: &[u8; 32], client: bool) -> Keys {
    let mut salt = [0u8; 64];
    salt[..32].copy_from_slice(client_pub);
    salt[32..].copy_from_slice(server_pub);
    let hk = Hkdf::<Sha256>::new(Some(&salt), shared);
    let mut okm = [0u8; 68];
    hk.expand(KDF_INFO, &mut okm).expect("길이가 HKDF 한도 안");
    let c2s = ChaCha20Poly1305::new(Key::from_slice(&okm[..32]));
    let s2c = ChaCha20Poly1305::new(Key::from_slice(&okm[32..64]));
    let tag = u32::from_le_bytes(okm[64..68].try_into().expect("4바이트"));
    let (send, recv) = if client { (c2s, s2c) } else { (s2c, c2s) };
    Keys { tag, send, recv }
}

/// 받은 순번 창: 가장 큰 순번과 그 아래 64개를 비트로 기억한다
#[derive(Default)]
struct ReplayWindow {
    highest: u64,
    bits: u64,
}

impl ReplayWindow {
    /// 처음 보는 순번이면 기록하고 true
    fn accept(&mut self, n: u64) -> bool {
        if n == 0 {
            return false;
        }
        if n > self.highest {
            let shift = n - self.highest;
            self.bits = if shift >= 64 { 0 } else { self.bits << shift };
            self.bits |= 1;
            self.highest = n;
            return true;
        }
        let back = self.highest - n;
        if back >= 64 || self.bits & (1 << back) != 0 {
            return false;
        }
        self.bits |= 1 << back;
        true
    }
}

struct Session {
    keys: Keys,
    next_send: Cell<u64>,
    window: ReplayWindow,
    last_heard: Instant,
}

impl Session {
    fn new(keys: Keys) -> Self {
        Self {
            keys,
            next_send: Cell::new(1),
            window: ReplayWindow::default(),
            last_heard: Instant::now(),
        }
    }

    fn seal(&self, plain: &[u8]) -> Vec<u8> {
        let n = self.next_send.get();
        self.next_send.set(n + 1);
        let mut out = Vec::with_capacity(plain.len() + OVERHEAD);
        out.push(DATA);
        out.extend_from_slice(&self.keys.tag.to_le_bytes());
        out.extend_from_slice(&n.to_le_bytes());
        let sealed = self
            .keys
            .send
            .encrypt(
                &nonce(n),
                Payload {
                    msg: plain,
                    aad: &out[..DATA_HEADER],
                },
            )
            .expect("암호화는 실패하지 않는다");
        out.extend_from_slice(&sealed);
        out
    }

    /// 풀리면 원문. 조작됐거나 다시 온 패킷이면 None.
    fn open(&mut self, packet: &[u8]) -> Option<Vec<u8>> {
        let n = u64::from_le_bytes(packet[5..13].try_into().ok()?);
        if n == 0 || n <= self.window.highest.saturating_sub(64) {
            return None;
        }
        let plain = self
            .keys
            .recv
            .decrypt(
                &nonce(n),
                Payload {
                    msg: &packet[DATA_HEADER..],
                    aad: &packet[..DATA_HEADER],
                },
            )
            .ok()?;
        // 인증이 통과한 뒤에만 창을 움직인다 (가짜 패킷으로 창을 밀어낼 수 없게)
        if !self.window.accept(n) {
            return None;
        }
        self.last_heard = Instant::now();
        Some(plain)
    }
}

fn nonce(n: u64) -> Nonce {
    let mut b = [0u8; 12];
    b[4..].copy_from_slice(&n.to_le_bytes());
    *Nonce::from_slice(&b)
}

fn data_tag(packet: &[u8]) -> Option<u32> {
    (packet.len() >= DATA_HEADER + TAG_LEN && packet[0] == DATA)
        .then(|| u32::from_le_bytes(packet[1..5].try_into().expect("4바이트")))
}

fn signed_bytes(client_pub: &[u8; 32], server_pub: &[u8; 32]) -> Vec<u8> {
    [SIGN_CONTEXT, client_pub, server_pub].concat()
}

// ───────── 서버 쪽 ─────────

/// 암호화된 서버 소켓. 손잡기는 `receive` 안에서 알아서 처리하고, 풀린 데이터만 돌려준다.
pub struct SecureServer {
    endpoint: Endpoint,
    identity: ServerIdentity,
    /// 주소별 세션. 다시 손잡으면 새 세션이 생기고, 새 세션으로 데이터가 오면 옛것을 버린다.
    peers: HashMap<SocketAddr, Vec<Session>>,
    last_prune: Instant,
}

impl SecureServer {
    pub fn new(endpoint: Endpoint, identity: ServerIdentity) -> Self {
        Self {
            endpoint,
            identity,
            peers: HashMap::new(),
            last_prune: Instant::now(),
        }
    }

    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.endpoint.local_addr()
    }

    pub fn public_key(&self) -> [u8; 32] {
        self.identity.public_key()
    }

    pub fn simulate(&mut self, conditions: Conditions) {
        self.endpoint.simulate(conditions);
    }

    pub fn flush(&self) {
        self.endpoint.flush();
    }

    /// 이 주소와의 세션을 잊는다 (접속 종료)
    pub fn forget(&mut self, addr: SocketAddr) {
        self.peers.remove(&addr);
    }

    /// 손잡은 상대에게만 보낸다. 세션이 없으면 false.
    pub fn send(&self, to: SocketAddr, bytes: &[u8]) -> bool {
        debug_assert!(bytes.len() <= MAX_PACKET, "패킷이 너무 큼: {}", bytes.len());
        let Some(session) = self.peers.get(&to).and_then(|s| s.first()) else {
            return false;
        };
        let packet = session.seal(bytes);
        self.endpoint.send(to, &packet)
    }

    pub fn receive(&mut self) -> Option<(SocketAddr, Vec<u8>)> {
        if self.last_prune.elapsed() > Duration::from_secs(5) {
            self.last_prune = Instant::now();
            self.peers.retain(|_, sessions| {
                sessions.retain(|s| s.last_heard.elapsed() < SESSION_IDLE);
                !sessions.is_empty()
            });
        }
        while let Some((from, packet)) = self.endpoint.receive() {
            match packet.first() {
                Some(&CLIENT_HELLO) => self.on_hello(from, &packet),
                Some(&DATA) => {
                    let Some(tag) = data_tag(&packet) else {
                        continue;
                    };
                    let Some(sessions) = self.peers.get_mut(&from) else {
                        continue;
                    };
                    let Some(i) = sessions.iter().position(|s| s.keys.tag == tag) else {
                        continue;
                    };
                    let Some(plain) = sessions[i].open(&packet) else {
                        continue;
                    };
                    // 이 세션으로 말이 왔다: 이것이 지금 세션, 나머지는 버린다
                    if i != 0 || sessions.len() > 1 {
                        let current = sessions.swap_remove(i);
                        sessions.clear();
                        sessions.push(current);
                    }
                    return Some((from, plain));
                }
                _ => {}
            }
        }
        None
    }

    fn on_hello(&mut self, from: SocketAddr, packet: &[u8]) {
        if packet.len() < CLIENT_HELLO_LEN
            || packet[1..5] != MAGIC
            || packet[5] != HANDSHAKE_VERSION
        {
            return;
        }
        let client_pub: [u8; 32] = packet[6..38].try_into().expect("32바이트");
        let total: usize = self.peers.values().map(Vec::len).sum();
        if total >= MAX_SESSIONS && !self.peers.contains_key(&from) {
            return;
        }
        let Ok(secret) = random::<32>().map(StaticSecret::from) else {
            return;
        };
        let server_pub = PublicKey::from(&secret).to_bytes();
        let shared = secret.diffie_hellman(&PublicKey::from(client_pub));
        if !shared.was_contributory() {
            return; // 약한 공개키로 공유 비밀을 0으로 만들려는 시도
        }
        let keys = derive(shared.as_bytes(), &client_pub, &server_pub, false);
        let signature = self
            .identity
            .signing
            .sign(&signed_bytes(&client_pub, &server_pub));

        let mut reply = Vec::with_capacity(SERVER_HELLO_LEN);
        reply.push(SERVER_HELLO);
        reply.extend_from_slice(&server_pub);
        reply.extend_from_slice(&self.identity.public_key());
        reply.extend_from_slice(&signature.to_bytes());
        self.endpoint.send(from, &reply);

        // 새 세션은 뒤에 붙인다: 데이터가 오기 전까지는 옛 세션으로 계속 보낸다
        let sessions = self.peers.entry(from).or_default();
        sessions.truncate(1);
        sessions.push(Session::new(keys));
    }
}

// ───────── 클라이언트 쪽 ─────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecureError {
    /// 서버 신원 키가 기억해 둔 것과 다르다 (중간에 누가 끼어들었거나, 서버가 바뀌었다)
    KeyMismatch { expected: [u8; 32], got: [u8; 32] },
}

/// 손잡기 중인 상태: (내 임시 공개키, 비밀키, 마지막으로 보낸 때)
type Pending = Option<([u8; 32], StaticSecret, Instant)>;

/// 서버 하나와 이야기하는 암호화된 클라이언트 소켓
pub struct SecureClient {
    endpoint: Endpoint,
    server: SocketAddr,
    /// 믿는 서버 신원 키 (None이면 처음 받는 키를 믿고 기억한다)
    trusted: Option<[u8; 32]>,
    pending: RefCell<Pending>,
    session: Option<Session>,
    queue: RefCell<Vec<Vec<u8>>>,
    error: Option<SecureError>,
}

impl SecureClient {
    pub fn new(endpoint: Endpoint, server: SocketAddr, trusted: Option<[u8; 32]>) -> Self {
        Self {
            endpoint,
            server,
            trusted,
            pending: RefCell::new(None),
            session: None,
            queue: RefCell::new(Vec::new()),
            error: None,
        }
    }

    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.endpoint.local_addr()
    }

    pub fn simulate(&mut self, conditions: Conditions) {
        self.endpoint.simulate(conditions);
    }

    pub fn flush(&self) {
        self.endpoint.flush();
    }

    pub fn established(&self) -> bool {
        self.session.is_some()
    }

    /// 믿고 있는 서버 신원 키 (처음 접속해 배운 것 포함)
    pub fn server_key(&self) -> Option<[u8; 32]> {
        self.trusted
    }

    pub fn error(&self) -> Option<&SecureError> {
        self.error.as_ref()
    }

    /// 세션을 버리고 다음 보낼 때 다시 손잡는다 (서버가 재시작했을 때 등)
    pub fn reset(&mut self) {
        self.session = None;
        *self.pending.get_mut() = None;
        self.queue.get_mut().clear();
    }

    /// 서버에게 보낸다. 아직 손잡기 전이면 모아 두고 손잡기를 시작한다.
    pub fn send(&self, to: SocketAddr, bytes: &[u8]) -> bool {
        debug_assert!(bytes.len() <= MAX_PACKET, "패킷이 너무 큼: {}", bytes.len());
        if to != self.server || self.error.is_some() {
            return false;
        }
        match &self.session {
            Some(session) => {
                let packet = session.seal(bytes);
                self.endpoint.send(to, &packet)
            }
            None => {
                let mut queue = self.queue.borrow_mut();
                if queue.len() < MAX_QUEUED {
                    queue.push(bytes.to_vec());
                }
                drop(queue);
                self.hello();
                true
            }
        }
    }

    fn hello(&self) {
        let mut pending = self.pending.borrow_mut();
        let due = pending
            .as_ref()
            .is_none_or(|(_, _, sent)| sent.elapsed() >= HELLO_RETRY);
        if !due {
            return;
        }
        // 다시 보낼 때도 같은 임시 키를 쓴다 (답장이 늦게 와도 맞출 수 있게)
        let (public, secret) = match pending.take() {
            Some((p, s, _)) => (p, s),
            None => {
                let Ok(secret) = random::<32>().map(StaticSecret::from) else {
                    return;
                };
                (PublicKey::from(&secret).to_bytes(), secret)
            }
        };
        let mut packet = vec![0u8; CLIENT_HELLO_LEN];
        packet[0] = CLIENT_HELLO;
        packet[1..5].copy_from_slice(&MAGIC);
        packet[5] = HANDSHAKE_VERSION;
        packet[6..38].copy_from_slice(&public);
        self.endpoint.send(self.server, &packet);
        *pending = Some((public, secret, Instant::now()));
    }

    pub fn receive(&mut self) -> Option<(SocketAddr, Vec<u8>)> {
        if self.session.is_none() && self.pending.get_mut().is_some() {
            self.hello(); // 답이 없으면 다시 보낸다
        }
        while let Some((from, packet)) = self.endpoint.receive() {
            if from != self.server {
                continue;
            }
            match packet.first() {
                Some(&SERVER_HELLO) => self.on_server_hello(&packet),
                Some(&DATA) => {
                    let Some(session) = &mut self.session else {
                        continue;
                    };
                    if data_tag(&packet) != Some(session.keys.tag) {
                        continue;
                    }
                    if let Some(plain) = session.open(&packet) {
                        return Some((from, plain));
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn on_server_hello(&mut self, packet: &[u8]) {
        if packet.len() != SERVER_HELLO_LEN {
            return;
        }
        let Some((client_pub, _, _)) = self.pending.get_mut().as_ref() else {
            return;
        };
        let client_pub = *client_pub;
        let server_pub: [u8; 32] = packet[1..33].try_into().expect("32바이트");
        let identity: [u8; 32] = packet[33..65].try_into().expect("32바이트");
        let signature = Signature::from_bytes(&packet[65..129].try_into().expect("64바이트"));
        let Ok(verifying) = VerifyingKey::from_bytes(&identity) else {
            return;
        };
        if verifying
            .verify(&signed_bytes(&client_pub, &server_pub), &signature)
            .is_err()
        {
            return; // 서명이 틀린 답장은 가짜
        }
        match self.trusted {
            Some(expected) if expected != identity => {
                self.error = Some(SecureError::KeyMismatch {
                    expected,
                    got: identity,
                });
                *self.pending.get_mut() = None;
                self.queue.get_mut().clear();
                return;
            }
            Some(_) => {}
            None => self.trusted = Some(identity),
        }
        let Some((_, secret, _)) = self.pending.get_mut().take() else {
            return;
        };
        let shared = secret.diffie_hellman(&PublicKey::from(server_pub));
        if !shared.was_contributory() {
            return;
        }
        let session = Session::new(derive(shared.as_bytes(), &client_pub, &server_pub, true));
        for bytes in std::mem::take(self.queue.get_mut()) {
            let p = session.seal(&bytes);
            self.endpoint.send(self.server, &p);
        }
        self.session = Some(session);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(trusted: Option<[u8; 32]>) -> (SecureServer, SecureClient, ServerIdentity) {
        let identity = ServerIdentity::from_seed([7; 32]);
        let copy = ServerIdentity::from_seed(identity.seed());
        let server = SecureServer::new(Endpoint::bind("127.0.0.1:0").unwrap(), identity);
        let addr = server.local_addr().unwrap();
        let client = SecureClient::new(Endpoint::bind("127.0.0.1:0").unwrap(), addr, trusted);
        (server, client, copy)
    }

    /// 양쪽을 번갈아 돌리며 받은 것을 모은다
    fn run(server: &mut SecureServer, client: &mut SecureClient) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
        let (mut at_server, mut at_client) = (Vec::new(), Vec::new());
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(2));
            while let Some((_, b)) = server.receive() {
                at_server.push(b);
            }
            while let Some((_, b)) = client.receive() {
                at_client.push(b);
            }
        }
        (at_server, at_client)
    }

    #[test]
    fn handshake_then_both_ways() {
        let (mut server, mut client, identity) = pair(None);
        let server_addr = server.local_addr().unwrap();
        client.send(server_addr, b"hello");
        let (got, _) = run(&mut server, &mut client);
        assert_eq!(
            got,
            vec![b"hello".to_vec()],
            "손잡기 전에 보낸 것도 전달된다"
        );
        assert!(client.established());
        assert_eq!(
            client.server_key(),
            Some(identity.public_key()),
            "처음 키를 기억한다"
        );

        let client_addr = client.local_addr().unwrap();
        assert!(server.send(client_addr, b"welcome"));
        client.send(server_addr, b"again");
        let (got_s, got_c) = run(&mut server, &mut client);
        assert_eq!(got_s, vec![b"again".to_vec()]);
        assert_eq!(got_c, vec![b"welcome".to_vec()]);
    }

    #[test]
    fn wrong_server_key_is_refused() {
        let (mut server, mut client, _) = pair(Some([9; 32]));
        let server_addr = server.local_addr().unwrap();
        client.send(server_addr, b"secret token");
        let (got, _) = run(&mut server, &mut client);
        assert!(got.is_empty(), "키가 다르면 아무것도 보내지 않는다");
        assert!(matches!(
            client.error(),
            Some(SecureError::KeyMismatch { .. })
        ));
        assert!(!client.established());
    }

    #[test]
    fn tampered_and_replayed_packets_are_dropped() {
        let identity = ServerIdentity::from_seed([3; 32]);
        let server_pub = [1u8; 32];
        let client_pub = [2u8; 32];
        let shared = [5u8; 32];
        let mut a = Session::new(derive(&shared, &client_pub, &server_pub, true));
        let mut b = Session::new(derive(&shared, &client_pub, &server_pub, false));
        let p1 = a.seal(b"one");
        let p2 = a.seal(b"two");
        assert_eq!(b.open(&p2).as_deref(), Some(&b"two"[..]));
        assert_eq!(
            b.open(&p1).as_deref(),
            Some(&b"one"[..]),
            "순서가 바뀌어도 받는다"
        );
        assert_eq!(b.open(&p1), None, "같은 패킷이 다시 오면 버린다");
        let mut bad = a.seal(b"three");
        let last = bad.len() - 1;
        bad[last] ^= 1;
        assert_eq!(b.open(&bad), None, "조작된 패킷은 버린다");
        // 순번을 바꿔치기해도 머리가 인증되므로 풀리지 않는다
        let mut moved = a.seal(b"four");
        moved[5] = moved[5].wrapping_add(10);
        assert_eq!(b.open(&moved), None);
        // 반대 방향 키로는 풀리지 않는다
        let back = b.seal(b"x");
        assert_eq!(b.open(&back), None);
        assert_eq!(a.open(&back).as_deref(), Some(&b"x"[..]));
        let _ = identity;
    }

    #[test]
    fn reconnect_with_new_handshake() {
        let (mut server, mut client, _) = pair(None);
        let server_addr = server.local_addr().unwrap();
        client.send(server_addr, b"first");
        run(&mut server, &mut client);
        let key = client.server_key();
        // 클라이언트가 다시 손잡는다 (예: 서버 응답이 끊겨 재접속)
        client.reset();
        client.send(server_addr, b"second");
        let (got, _) = run(&mut server, &mut client);
        assert_eq!(got, vec![b"second".to_vec()]);
        assert_eq!(client.server_key(), key);
        // 서버는 새 세션으로 답한다
        assert!(server.send(client.local_addr().unwrap(), b"ok"));
        let (_, got) = run(&mut server, &mut client);
        assert_eq!(got, vec![b"ok".to_vec()]);
    }

    #[test]
    fn replay_window() {
        let mut w = ReplayWindow::default();
        assert!(w.accept(1));
        assert!(w.accept(3));
        assert!(w.accept(2));
        assert!(!w.accept(2));
        assert!(w.accept(100));
        assert!(!w.accept(30), "창보다 오래된 순번");
        assert!(w.accept(99));
        assert!(!w.accept(0));
    }

    #[test]
    fn fingerprint_is_short() {
        assert_eq!(fingerprint(&[0xab; 32]), "abab-abab-abab-abab");
    }
}
