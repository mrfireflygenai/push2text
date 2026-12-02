# Push2Text

**100% офлайн-приложение для быстрой голосовой диктовки с нулевой сетевой активностью.**  
*100% offline, zero-network voice-to-text dictation powered by GigaAM-v4 and ONNX Runtime (CPU).*

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

## Ключевые особенности

* **Полная приватность:** ноль сетевых запросов, ноль телеметрии, ноль облачных API. В проекте на уровне сборки запрещены HTTP/TLS-крейты (`deny.toml`), в WebView действует строгий CSP (`connect-src 'none'`), а на Linux доступен профиль **AppArmor** с явным `deny network`.
* **Высокая скорость на CPU:** база на компактной модели **GigaAM-v4** (INT8 ONNX, ~60 мс на 4 секунды речи на обычном CPU) с нативной пунктуацией и заглавными буквами, без необходимости в GPU и тяжёлых драйверах.
* **Умная работа со звуком:** детектор речи **Silero VAD (ONNX)** обрезает тишину и автоматически разбивает длинную речь по паузам.
* **Удобный ввод (X11 и Wayland):** режимы **Push-to-Talk** и **Toggle**, локальный Unix-сокет IPC (`push2text-desktop --toggle`) для Wayland-композиторов, вставка через буфер обмена с восстановлением прежнего содержимого (`Ctrl+V`, в терминалах `Ctrl+Shift+V`), компактный оверлей без перехвата фокуса, локальная история, словарь автозамен и встроенная офлайн-диагностика.
* **Clean-room модели:** все модели воспроизводимо собираются напрямую из официальных MIT-репозиториев (`ai-sage/GigaAM-v4` и `snakers4/silero-vad`) с помощью [`scripts/export_models.py`](scripts/export_models.py).

## Архитектура репозитория

```text
push2text/
├── crates/
│   ├── asr-core/        # Ядро ASR: ONNX Runtime (GigaAM-v4 + Silero VAD), HTK Mel, CTC, автозамены
│   └── platform/        # Кроссплатформенные адаптеры: PipeWire/CPAL, X11/Wayland вставка и хоткеи, автозапуск
├── apps/
│   └── desktop/         # Tauri v2 + React + TypeScript + Tailwind CSS + локальный IPC (--toggle)
├── packaging/
│   └── linux/           # Профиль AppArmor (deny network) для Linux
├── scripts/             # Clean-room экспорт моделей и сборка Linux .deb
├── docs/
│   └── PRODUCT_SPEC.md  # Подробная спецификация и план разработки
├── deny.toml            # Политика лицензий и запрет сетевых зависимостей
└── SECURITY.md          # Модель угроз и гарантии приватности
```

## Дорожная карта

* [x] **Фаза 0:** Каркас Cargo workspace, Tauri v2, политики безопасности (`deny.toml`, `SECURITY.md`)
* [x] **Фаза 1:** Ядро `crates/asr-core` (ONNX Runtime, HTK Mel, Silero VAD, CTC, валидация ONNX, тесты)
* [x] **Фаза 2:** Desktop MVP для Linux (X11): PipeWire-захват звука, PTT/Toggle хоткеи, безопасная вставка, трей, оверлей, настройки, история, помощь
* [x] **Фаза 3:** Wayland (`--toggle` Unix-сокет IPC, `wl-clipboard`/`ydotool`/`wtype`), clean-room экспорт моделей, профиль AppArmor, `.deb` упаковка, CI и `strace`-аудит трафика
* [x] **Фаза 4:** Портирование на Windows и macOS (`SendInput`/`GetAsyncKeyState`/`HKCU Run`, `CGEvent`/`Accessibility`/`LaunchAgent`, `Info.plist`, скрипты сборки NSIS/MSI/DMG и 3-OS CI-матрица)
* [ ] **Фаза 5:** Мобильная системная клавиатура `Push2Text Keyboard` (Android / iOS) через `UniFFI`

## Использование на Linux, Windows и macOS

* **Linux (X11):** глобальный хоткей (по умолчанию `RightAlt`, можно выбрать `F8`, `F9`, `Ctrl+Space` и др.) и вставка работают «из коробки».
* **Linux (Wayland):** назначьте системную горячую клавишу в настройках композитора (GNOME, KDE, Sway, Hyprland) на команду:
  ```bash
  push2text-desktop --toggle
  ```
  Команда отправляет сигнал работающему процессу через локальный Unix-сокет `$XDG_RUNTIME_DIR/push2text.sock` (права `0600`, без сети). Для автовставки на Wayland установите `wl-clipboard` (`wl-copy`, `wl-paste`) и `ydotool` (или `wtype`).
* **Windows (10/11):** глобальные хоткеи (`GetAsyncKeyState`), вставка (`Ctrl+V` через `SendInput`), WASAPI-захват звука и автозапуск (`HKCU\...\Run`). Сборка установщиков (`.exe`/`.msi`): `scripts\package_windows.ps1`.
* **macOS (12+):** глобальные хоткеи (`CGEventSourceKeyState`), вставка (`Cmd+V` через `CGEvent`), LaunchAgent автозапуск и описание микрофона в `Info.plist`. При первом запуске выдайте разрешения **Микрофон** и **Универсальный доступ (Accessibility)**. Сборка `.dmg`/`.app`: `./scripts/package_macos.sh`.

## Сборка и проверка приватности

```bash
# 1. Тесты Rust-ядра, платформенного слоя и локального IPC
cargo test --workspace
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml

# 2. Clean-room экспорт и проверка SHA-256 моделей (GigaAM-v4 + Silero VAD)
python3 scripts/export_models.py --output-dir ./models

# 3. Сборка автономных офлайн-пакетов .deb и .AppImage («всё включено» — с моделями и ONNX Runtime)
# (флаг --lite собирает облегчённые пакеты без моделей внутри)
./scripts/package_linux.sh

# 4. Установка строгого профиля AppArmor (запрет любой IP-сети на уровне ядра)
sudo install -Dm644 packaging/linux/apparmor-push2text /etc/apparmor.d/usr.bin.push2text-desktop
sudo apparmor_parser -r /etc/apparmor.d/usr.bin.push2text-desktop

# 5. Независимая проверка нулевого сетевого трафика
strace -f -e trace=network push2text-desktop
```

Подробнее см. в [docs/PROJECT_STATE.md](docs/PROJECT_STATE.md), [docs/PRODUCT_SPEC.md](docs/PRODUCT_SPEC.md) и [scripts/README.md](scripts/README.md).

## Лицензия

Код **Push2Text** распространяется под лицензией [MIT](LICENSE).  
Сторонние компоненты и модели указаны в [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).
