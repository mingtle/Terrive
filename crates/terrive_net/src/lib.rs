//! Terrive 네트워크 기초: 직접 만든 바이너리 직렬화 + UDP 엔드포인트.
//! 외부 의존성 없이 표준 라이브러리만 쓴다.
//!
//! 원칙: 네트워크에서 온 바이트는 절대 믿지 않는다.
//! 읽기는 모두 `Option`을 돌려주고, 잘못된 패킷은 패닉 없이 버린다.

mod lag;
pub mod secure;

use std::cell::RefCell;
use std::io::ErrorKind;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::Instant;

use terrive_math::Vec3;

pub use lag::Conditions;
use lag::LagQueue;

/// 인터넷 경로에서 쪼개지지 않는 안전한 UDP 패킷 크기
pub const MAX_PACKET: usize = 1200;

/// 문자열 최대 길이 (바이트)
pub const MAX_STRING: usize = 64;
/// 긴 글(채팅 등) 최대 길이 (바이트)
pub const MAX_TEXT: usize = 480;

// ── 쓰기 ────────────────────────────────────────────────

#[derive(Default)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(MAX_PACKET),
        }
    }

    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.buf.push(v);
        self
    }

    pub fn bool(&mut self, v: bool) -> &mut Self {
        self.u8(v as u8)
    }

    pub fn u16(&mut self, v: u16) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn u64(&mut self, v: u64) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn f32(&mut self, v: f32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn f64(&mut self, v: f64) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn vec3(&mut self, v: Vec3) -> &mut Self {
        self.f32(v.x).f32(v.y).f32(v.z)
    }

    /// 고정 길이 바이트 (길이는 양쪽이 미리 안다)
    pub fn bytes(&mut self, v: &[u8]) -> &mut Self {
        self.buf.extend_from_slice(v);
        self
    }

    /// 길이(u8) + UTF-8 바이트. 너무 길면 글자 경계에서 자른다.
    pub fn string(&mut self, s: &str) -> &mut Self {
        let mut end = s.len().min(MAX_STRING);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        self.u8(end as u8);
        self.buf.extend_from_slice(&s.as_bytes()[..end]);
        self
    }

    /// 길이(u16) + UTF-8 바이트. 채팅처럼 긴 글용. 너무 길면 글자 경계에서 자른다.
    pub fn text(&mut self, s: &str) -> &mut Self {
        let mut end = s.len().min(MAX_TEXT);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        self.u16(end as u16);
        self.buf.extend_from_slice(&s.as_bytes()[..end]);
        self
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

// ── 읽기 ────────────────────────────────────────────────

pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let bytes = self.buf.get(self.pos..self.pos + N)?;
        self.pos += N;
        bytes.try_into().ok()
    }

    /// 고정 길이 바이트 배열
    pub fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take()
    }

    pub fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }

    pub fn bool(&mut self) -> Option<bool> {
        match self.u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    pub fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }

    pub fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }

    pub fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_le_bytes)
    }

    /// NaN·무한대는 거부한다 (조작된 패킷이 물리 계산을 망가뜨리지 못하게)
    pub fn f32(&mut self) -> Option<f32> {
        self.take()
            .map(f32::from_le_bytes)
            .filter(|v| v.is_finite())
    }

    pub fn f64(&mut self) -> Option<f64> {
        self.take()
            .map(f64::from_le_bytes)
            .filter(|v| v.is_finite())
    }

    pub fn vec3(&mut self) -> Option<Vec3> {
        Some(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }

    pub fn string(&mut self) -> Option<String> {
        let len = self.u8()? as usize;
        if len > MAX_STRING {
            return None;
        }
        let bytes = self.buf.get(self.pos..self.pos + len)?;
        self.pos += len;
        String::from_utf8(bytes.to_vec()).ok()
    }

    pub fn text(&mut self) -> Option<String> {
        let len = self.u16()? as usize;
        if len > MAX_TEXT {
            return None;
        }
        let bytes = self.buf.get(self.pos..self.pos + len)?;
        self.pos += len;
        String::from_utf8(bytes.to_vec()).ok()
    }

    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    pub fn is_empty(&self) -> bool {
        self.remaining() == 0
    }
}

// ── UDP ─────────────────────────────────────────────────

/// 논블로킹 UDP 소켓. 게임 루프에서 매 틱 `receive`로 쌓인 패킷을 모두 꺼낸다.
pub struct Endpoint {
    socket: UdpSocket,
    buf: Box<[u8; 2048]>,
    /// 지연 시뮬레이터 (보내는 쪽, 받는 쪽). 시험할 때만 켠다.
    lag: Option<(RefCell<LagQueue>, LagQueue)>,
}

impl Endpoint {
    /// 서버: "0.0.0.0:7777", 클라이언트: "0.0.0.0:0" (아무 포트)
    pub fn bind(addr: impl ToSocketAddrs) -> std::io::Result<Self> {
        let socket = UdpSocket::bind(addr)?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            buf: Box::new([0; 2048]),
            lag: None,
        })
    }

    /// 지연 시뮬레이터를 켠다. 보내는 패킷과 받는 패킷 모두에 `conditions`가 적용된다.
    pub fn simulate(&mut self, conditions: Conditions) {
        if conditions.is_perfect() {
            self.lag = None;
            return;
        }
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        self.lag = Some((
            RefCell::new(LagQueue::new(conditions, seed)),
            LagQueue::new(conditions, seed.rotate_left(17) ^ 0x9E37_79B9),
        ));
    }

    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// 보내기 실패(상대가 없음 등)는 UDP 특성상 무시하고 false만 돌려준다.
    pub fn send(&self, to: SocketAddr, bytes: &[u8]) -> bool {
        debug_assert!(
            bytes.len() <= secure::MAX_WIRE,
            "패킷이 너무 큼: {}",
            bytes.len()
        );
        if let Some((outgoing, _)) = &self.lag {
            outgoing
                .borrow_mut()
                .push(to, bytes.to_vec(), Instant::now());
            self.flush();
            return true;
        }
        self.socket.send_to(bytes, to).is_ok()
    }

    /// 지연 시뮬레이터에서 보낼 시간이 된 패킷을 실제로 보낸다. (`receive`도 이것을 부른다)
    pub fn flush(&self) {
        if let Some((outgoing, _)) = &self.lag {
            let now = Instant::now();
            while let Some((to, bytes)) = outgoing.borrow_mut().pop_due(now) {
                let _ = self.socket.send_to(&bytes, to);
            }
        }
    }

    /// 지금 도착해 있는 패킷을 하나 꺼낸다. 없으면 None.
    pub fn receive(&mut self) -> Option<(SocketAddr, Vec<u8>)> {
        if self.lag.is_none() {
            return self.receive_raw();
        }
        self.flush();
        let now = Instant::now();
        while let Some(packet) = self.receive_raw() {
            if let Some((_, incoming)) = &mut self.lag {
                incoming.push(packet.0, packet.1, now);
            }
        }
        self.lag.as_mut()?.1.pop_due(now)
    }

    fn receive_raw(&mut self) -> Option<(SocketAddr, Vec<u8>)> {
        loop {
            match self.socket.recv_from(&mut self.buf[..]) {
                Ok((n, from)) => {
                    if n > secure::MAX_WIRE {
                        continue; // 규격보다 큰 패킷은 버린다
                    }
                    return Some((from, self.buf[..n].to_vec()));
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return None,
                // Windows: 상대 포트가 닫혀 있으면 다음 recv가 ConnectionReset으로 실패한다. 무시.
                Err(e) if e.kind() == ErrorKind::ConnectionReset => continue,
                Err(_) => return None,
            }
        }
    }
}

pub fn resolve(addr: &str) -> std::io::Result<SocketAddr> {
    addr.to_socket_addrs()?
        .next()
        .ok_or_else(|| std::io::Error::new(ErrorKind::NotFound, "주소를 찾을 수 없음"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut w = Writer::new();
        w.u8(7)
            .bool(true)
            .u16(65000)
            .u32(123_456)
            .u64(u64::MAX - 1)
            .f32(-1.5)
            .f64(12345.678)
            .vec3(Vec3::new(1.0, 2.0, 3.0))
            .string("테리브")
            .bytes(&[9, 8, 7]);
        let mut r = Reader::new(w.as_bytes());
        assert_eq!(r.u8(), Some(7));
        assert_eq!(r.bool(), Some(true));
        assert_eq!(r.u16(), Some(65000));
        assert_eq!(r.u32(), Some(123_456));
        assert_eq!(r.u64(), Some(u64::MAX - 1));
        assert_eq!(r.f32(), Some(-1.5));
        assert_eq!(r.f64(), Some(12345.678));
        assert_eq!(r.vec3(), Some(Vec3::new(1.0, 2.0, 3.0)));
        assert_eq!(r.string().as_deref(), Some("테리브"));
        assert_eq!(r.array::<3>(), Some([9, 8, 7]));
        assert!(r.is_empty());
        assert_eq!(Reader::new(&[1, 2]).array::<3>(), None);
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(Reader::new(&[1, 2]).u32(), None, "짧은 패킷");
        assert_eq!(Reader::new(&[2]).bool(), None, "잘못된 bool");
        let nan = f32::NAN.to_le_bytes();
        assert_eq!(Reader::new(&nan).f32(), None, "NaN 거부");
        assert_eq!(Reader::new(&[200, b'a']).string(), None, "너무 긴 문자열");
        assert_eq!(
            Reader::new(&[3, b'a']).string(),
            None,
            "길이보다 짧은 문자열"
        );
        assert_eq!(Reader::new(&[2, 0xff, 0xfe]).string(), None, "UTF-8 아님");
    }

    #[test]
    fn long_string_is_truncated_on_char_boundary() {
        let s = "가".repeat(40); // 120바이트
        let mut w = Writer::new();
        w.string(&s);
        let out = Reader::new(w.as_bytes()).string().unwrap();
        assert!(out.len() <= MAX_STRING);
        assert!(out.chars().all(|c| c == '가'));
    }

    #[test]
    fn udp_loopback() {
        let mut a = Endpoint::bind("127.0.0.1:0").unwrap();
        let b = Endpoint::bind("127.0.0.1:0").unwrap();
        let a_addr = a.local_addr().unwrap();
        assert!(b.send(a_addr, b"hello"));
        let start = std::time::Instant::now();
        loop {
            if let Some((_, data)) = a.receive() {
                assert_eq!(data, b"hello");
                break;
            }
            assert!(start.elapsed().as_secs() < 2, "패킷이 오지 않음");
            std::thread::yield_now();
        }
    }

    #[test]
    fn simulated_latency_on_loopback() {
        let mut a = Endpoint::bind("127.0.0.1:0").unwrap();
        let mut b = Endpoint::bind("127.0.0.1:0").unwrap();
        b.simulate(Conditions {
            latency: std::time::Duration::from_millis(60),
            ..Default::default()
        });
        let a_addr = a.local_addr().unwrap();
        let start = std::time::Instant::now();
        b.send(a_addr, b"late");
        loop {
            b.flush();
            if let Some((_, data)) = a.receive() {
                assert_eq!(data, b"late");
                break;
            }
            assert!(start.elapsed().as_secs() < 2, "패킷이 오지 않음");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(start.elapsed() >= std::time::Duration::from_millis(60));
    }
}
