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
cargo run -p terrive_client
cargo run -p terrive_server
```

조작: WASD 이동 · Shift 달리기 · Space 점프 · 우클릭 드래그/QE/방향키 시점 · 휠 줌 · T 시간 빨리 · Esc 종료

## 라이선스 원칙

의존성은 MIT/Apache-2.0/BSD/Zlib 등 허용적 라이선스만 쓴다 (`deny.toml`, CI에서 검사).
에셋은 직접 제작하거나 CC0만 사용한다.
