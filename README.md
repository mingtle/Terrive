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

## 실시간 동기화

- 서버와 클라이언트 모두 초당 60틱으로 같은 이동 규칙을 돌린다. 스냅샷은 초당 20번.
- 내 캐릭터: 입력에 순번을 붙여 바로 움직이고(예측), 서버가 "몇 번까지 처리했다"고 알려오면
  서버 위치에서 남은 입력을 다시 적용한다(재조정). 차이는 화면에서 천천히 메운다.
- 입력은 최근 8틱 분을 겹쳐 보내서 패킷이 몇 개 사라져도 서버가 빠짐없이 받는다.
- 다른 플레이어: 약 0.1초 과거 시점을 앞뒤 스냅샷 사이로 보간해서 그린다.

조작: WASD 이동 · Shift 달리기 · Space 점프 · 우클릭 드래그/QE/방향키 시점 · 휠 줌 · T 시간 빨리 · Esc 종료

## 라이선스 원칙

의존성은 MIT/Apache-2.0/BSD/Zlib 등 허용적 라이선스만 쓴다 (`deny.toml`, CI에서 검사).
에셋은 직접 제작하거나 CC0만 사용한다.
