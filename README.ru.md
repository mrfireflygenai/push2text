[English](README.md) | **Русский**

# Push2Text

**100% офлайн-приложение для быстрой голосовой диктовки (русский и английский) с нулевой сетевой активностью на базе GigaAM-v4 и ONNX Runtime (CPU).**

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

## Ключевые особенности

* **Полная приватность и ноль сети:** ноль сетевых запросов, ноль телеметрии и облачных API. Сборка запрещает HTTP/TLS-крейты через [`deny.toml`](deny.toml), WebView защищён CSP `connect-src 'none'`, а для Linux доступен профиль [**AppArmor**](packaging/linux/apparmor-push2text) с `deny network`.
* **Русский и английский в одной модели:** компактная **GigaAM-v4** (INT8 ONNX, ~60 мс на 4 с речи на обычном CPU) с нативной пунктуацией, заглавными буквами и смешанной RU/EN-речью — без GPU и без переключения моделей.
* **Умная работа со звуком:** детектор речи **Silero VAD (ONNX)** обрезает тишину и разбивает длинную диктовку по паузам.
* **Бережная работа с буфером обмена (текст и картинки):** режимы **Push-to-Talk** и **Toggle** на Windows, macOS и Linux (X11 + Wayland). Сохраняет и восстанавливает **текст и изображения (до 32 МБ)**, а на Windows исключает временную вставку из журнала `Win+V`.
* **Только в трее и тихий автозапуск:** скрытие с панели задач по умолчанию (можно отключить в Настройках), тихий автозапуск с флагом `--minimized` сразу в трей и плавающий оверлей без перехвата фокуса.
* **Умные автозамены и приватная история:** при совпадении правила со всей фразой финальная точка убирается автоматически (плюс чекбокс «Убирать точку в конце» для конца длинных фраз). Локальная история (`0600`) **отключена по умолчанию**.
* **Двуязычный интерфейс:** полная поддержка **русского** и **английского** языков для интерфейса, меню трея и диагностики (`Авто` по локали ОС).
* **Clean-room модели:** воспроизводимо экспортируются напрямую из официальных MIT-репозиториев (`ai-sage/GigaAM-v4` и `snakers4/silero-vad`) скриптом [`scripts/export_models.py`](scripts/export_models.py).

## Архитектура репозитория

```text
push2text/
├── crates/
│   ├── asr-core/        # Ядро ASR: ONNX Runtime (GigaAM-v4 + Silero VAD), HTK Mel, CTC, автозамены
│   └── platform/        # Кроссплатформенные адаптеры: PipeWire/CPAL, хоткеи, буфер обмена (текст + картинки), автозапуск
├── apps/
│   └── desktop/         # Tauri v2 + React 19 + TypeScript + Tailwind v4 + локальный IPC (--toggle / --minimized)
├── packaging/
│   └── linux/           # Профиль AppArmor (deny network) для Linux
├── scripts/             # Clean-room экспорт моделей и сборка пакетов под Linux / Windows / macOS
├── docs/                # Спецификация продукта и статус проекта
├── deny.toml            # Политика лицензий и запрет сетевых зависимостей
└── SECURITY.md          # Модель угроз и гарантии приватности
```

## Использование на Windows, Linux и macOS

* **Windows (10/11, x64):** автономные установщики `.exe` (NSIS) и `.msi` со встроенными моделями и `onnxruntime.dll`. Глобальные хоткеи (`GetAsyncKeyState`), вставка (`SendInput`), WASAPI (`cpal`) и тихий автозапуск `HKCU\...\Run` (`--minimized`).
* **Linux (X11 и Wayland):** автономные пакеты `.deb` и `.AppImage`. На X11 хоткеи и вставка (`Ctrl+V` / `Ctrl+Shift+V` в терминалах) работают «из коробки». На Wayland назначьте глобальный хоткей композитора на `push2text-desktop --toggle` (локальный Unix-сокет `$XDG_RUNTIME_DIR/push2text.sock`, права `0600`) и установите `wl-clipboard` + `ydotool` (или `wtype`).
* **macOS (12+):** образ `.dmg` / `.app`. При первом запуске выдайте разрешения **Микрофон** и **Универсальный доступ (Accessibility)**.

## Сборка и проверка приватности

```bash
# 1. Тесты Rust-ядра, платформенного слоя и desktop-приложения
cargo test --workspace
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml

# 2. Clean-room экспорт и проверка SHA-256 моделей (GigaAM-v4 + Silero VAD)
python3 scripts/export_models.py --output-dir ./models

# 3. Сборка автономных офлайн-пакетов .deb и .AppImage
./scripts/package_linux.sh

# 4. Установка строгого профиля AppArmor (запрет IP-сети на уровне ядра)
sudo install -Dm644 packaging/linux/apparmor-push2text /etc/apparmor.d/usr.bin.push2text-desktop
sudo apparmor_parser -r /etc/apparmor.d/usr.bin.push2text-desktop

# 5. Независимая проверка нулевого сетевого трафика
strace -f -e trace=network push2text-desktop
```

Подробнее: [docs/USER_GUIDE.ru.md](docs/USER_GUIDE.ru.md) ([English](docs/USER_GUIDE.md)), [docs/PROJECT_STATE.md](docs/PROJECT_STATE.md), [docs/PRODUCT_SPEC.md](docs/PRODUCT_SPEC.md) и [scripts/README.md](scripts/README.md).

## Обратная связь и предложения новых функций

* **Идеи и обсуждения:** [GitHub Discussions](https://github.com/mrfireflygenai/push2text/discussions)
* **Отчёты об ошибках:** [GitHub Issues](https://github.com/mrfireflygenai/push2text/issues)

## Автор и поддержка

Автор проекта — **mrfireflygenai**. Push2Text распространяется бесплатно под лицензией MIT.  
Если приложение оказалось полезным — поставьте звезду на GitHub и делитесь идеями по улучшению!

## Лицензия

Код **Push2Text** распространяется под лицензией [MIT](LICENSE).  
Сторонние компоненты и модели указаны в [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).
