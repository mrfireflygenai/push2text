# Push2Text

**100% офлайн-приложение для быстрой голосовой диктовки с нулевой сетевой активностью.**  
*100% offline, zero-network voice-to-text dictation powered by GigaAM-v4 and ONNX Runtime (CPU).*

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

## Ключевые особенности

* **Полная приватность:** ноль сетевых запросов, ноль телеметрии, ноль облачных API. В проекте на уровне сборки запрещены HTTP/TLS-крейты (`deny.toml`), а в WebView действует строгий CSP (`connect-src 'none'`).
* **Высокая скорость на CPU:** база на компактной модели **GigaAM-v4** (INT8 ONNX, ~60 мс на 4 секунды речи на обычном CPU) с нативной пунктуацией и заглавными буквами, без необходимости в GPU и тяжёлых драйверах.
* **Умная работа со звуком:** детектор речи **Silero VAD (ONNX)** обрезает тишину и автоматически разбивает длинную речь по паузам.
* **Удобный ввод:** режимы **Push-to-Talk** и **Toggle**, вставка через буфер обмена с восстановлением прежнего содержимого (включая `Ctrl+Shift+V` в терминалах Linux), компактный оверлей без перехвата фокуса, локальная история, словарь автозамен и встроенная офлайн-диагностика.
* **Clean-room модели:** все модели воспроизводимо собираются напрямую из официальных MIT-репозиториев (`ai-sage/GigaAM-v4` и `snakers4/silero-vad`).

## Архитектура репозитория

```text
push2text/
├── crates/
│   ├── asr-core/        # Ядро ASR: ONNX Runtime (GigaAM-v4 + Silero VAD), HTK Mel, CTC, автозамены
│   └── platform/        # Кроссплатформенные трейты: AudioInput, HotkeyBackend, TextInjector, Autostart
├── apps/
│   └── desktop/         # Tauri v2 + React + TypeScript + Tailwind CSS
├── scripts/             # Clean-room скрипты экспорта и верификации моделей
├── docs/
│   └── PRODUCT_SPEC.md  # Подробная спецификация и план разработки
├── deny.toml            # Политика лицензий и запрет сетевых зависимостей
└── SECURITY.md          # Модель угроз и гарантии приватности
```

## Дорожная карта

* [x] **Фаза 0:** Каркас Cargo workspace, Tauri v2, политики безопасности (`deny.toml`, `SECURITY.md`)
* [ ] **Фаза 1:** Ядро `crates/asr-core` (ONNX Runtime, HTK Mel, Silero VAD, CTC, валидация ONNX, тесты)
* [ ] **Фаза 2:** Desktop MVP для Linux (X11): захват звука, PTT/Toggle хоткеи, безопасная вставка, трей, оверлей, настройки, история, помощь
* [ ] **Фаза 3:** Wayland, `.deb` / `AppImage`, аудит трафика (`strace`) и первые публичные релизы
* [ ] **Фаза 4:** Портирование на Windows и macOS + CI-сборка установщиков
* [ ] **Фаза 5:** Мобильная системная клавиатура `Push2Text Keyboard` (Android / iOS) через `UniFFI`

## Сборка из исходников (разработка)

```bash
# Проверка Rust-ядра и тестов
cargo test

# Сборка фронтенда Desktop-оболочки
cd apps/desktop
npm install
npm run build
```

Подробнее см. в [docs/PRODUCT_SPEC.md](docs/PRODUCT_SPEC.md) и [scripts/README.md](scripts/README.md).

## Лицензия

Код **Push2Text** распространяется под лицензией [MIT](LICENSE).  
Сторонние компоненты и модели указаны в [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).
