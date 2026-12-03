# Terrive

오프라인 생활을 온라인으로 옮긴 실시간 월드. 상용 엔진 없이 Rust로 직접 만든다.

## 구조

| 크레이트 | 역할 |
|---|---|
| `terrive_math` | 벡터·행렬 (직접 작성, 의존성 없음) |
| `terrive_core` | 월드 시간, 고정 틱, 결정적 난수 (의존성 없음) |
| `terrive_shared` | 클라이언트·서버 공용 규칙과 프로토콜 |
| `terrive_platform` | 창·입력 (winit을 감쌈) |
| `terrive_render` | 툰 렌더러 (wgpu를 감쌈) |
| `terrive_client` | 게임 클라이언트 |
| `terrive_server` | 권한 서버 |
| `terrive_store` | 계정·캐릭터·월드 저장 (메모리 / PostgreSQL) |

외부 크레이트는 `terrive_platform` / `terrive_render` 안에서만 쓴다. 언제든 교체할 수 있게 하기 위함이다.

## 실행

```
cargo run -p terrive_server                       # 서버 (UDP 7777)
cargo run -p terrive_client                       # 로컬 서버에 접속
cargo run -p terrive_client -- --server 1.2.3.4:7777 --name 민트
cargo run -p terrive_client -- --offline          # 혼자
cargo run -p terrive_client -- --lag 200 --jitter 40 --loss 5   # 지연 시뮬레이터 (왕복 200ms, 손실 5%)
cargo run -p terrive_client -- --screenshot shots # 창 없이 스크린샷만 저장
```

## 마을과 구역

- 지도(`terrive_shared::map`)는 서버와 클라이언트가 똑같이 만든다: 길, 회사 건물, 집, 가게, 나무.
- 구역마다 좌표 공간이 따로 있다: 바깥 마을(0), 회사 사무실(1) ... 다른 구역은 보이지도 부딪히지도 않는다.
- 회사 정문(빨간 매트)으로 걸어 들어가면 사무실 안으로, 사무실 남쪽 출입문으로 나오면 정문 앞으로 옮겨진다.
  문 통과도 이동 규칙의 일부라 클라이언트 예측과 서버 판정이 일치한다.
- 서버는 같은 구역의 가까운(바깥 70m) 사람만 보낸다. 실내는 같은 방이면 모두.
- 캐릭터가 있던 구역도 저장되어, 사무실에서 나갔다 다시 들어오면 사무실에서 시작한다.

## 계정과 저장

- 클라이언트는 처음 실행할 때 무작위 계정 토큰을 만들어 사용자 데이터 폴더에 보관한다
  (Windows `%APPDATA%\Terrive\profiles\default`). `--profile 이름`으로 계정을 나눠 쓸 수 있다.
- 서버는 토큰의 SHA-256 해시로 계정을 찾는다. 토큰 원문은 저장하지 않는다.
- 캐릭터 위치·생김새와 월드 시각은 접속 종료 때와 10초마다 저장된다.
- 데이터베이스 작업은 별도 스레드에서 처리해서 게임 루프가 멈추지 않는다.

PostgreSQL로 저장하려면:

```
docker run -d --name terrive-db -e POSTGRES_USER=terrive -e POSTGRES_PASSWORD=비밀번호 -e POSTGRES_DB=terrive -p 5432:5432 postgres:17
cargo run -p terrive_server -- --db postgres://terrive:비밀번호@localhost/terrive
```

`--db`가 없으면 메모리에만 저장한다 (서버를 끄면 사라짐). 표는 처음 연결할 때 자동으로 만들어진다.

> 현재 통신은 암호화되지 않는다. 토큰이 네트워크에서 엿보일 수 있으므로,
> 공개 서버를 열기 전에 암호화된 접속(키 교환 + 패킷 암호화)을 넣어야 한다.

## 실시간 동기화

- 서버와 클라이언트 모두 초당 60틱으로 같은 이동 규칙을 돌린다. 스냅샷은 초당 20번.
- 내 캐릭터: 입력에 순번을 붙여 바로 움직이고(예측), 서버가 "몇 번까지 처리했다"고 알려오면
  서버 위치에서 남은 입력을 다시 적용한다(재조정). 차이는 화면에서 천천히 메운다.
- 입력은 최근 8틱 분을 겹쳐 보내서 패킷이 몇 개 사라져도 서버가 빠짐없이 받는다.
- 다른 플레이어: 약 0.1초 과거 시점을 앞뒤 스냅샷 사이로 보간해서 그린다.

조작: WASD 이동 · Shift 달리기 · Space 점프 · 우클릭 드래그/QE/방향키 시점 · 휠 줌 · T 시간 빨리 · Esc 종료

## 라이선스 원칙

의존성은 MIT/Apache-2.0/BSD/Zlib 등 허용적 라이선스만 쓴다 (`deny.toml`, CI에서 검사).
에셋은 직접 제작하거나 CC0만 사용한다. 예외: 한글 글꼴 Noto Sans KR (SIL Open Font License 1.1,
`assets/fonts/OFL.txt`) — 게임과 함께 무료로 배포할 수 있고, 라이선스 문서를 함께 넣는다.
