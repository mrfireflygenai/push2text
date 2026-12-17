[English](README.md) | **Русский**

# Push2Text

**100% офлайн-приложение для быстрой голосовой диктовки (русский и английский) без доступа к сети и без видеокарты (GPU) — на базе GigaAM-Dev (ONNX RNN-T через ONNX Runtime) и Silero VAD (CPU): качество GigaAM-Dev и быстрый CPU-инференс ONNX Runtime на любом обычном офисном ПК.**

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

## Скачать (`v0.3.1`)

Готовые автономные офлайн-установщики (всё включено: модель GigaAM-Dev ONNX RNN-T, Silero VAD и ONNX Runtime, с общим `SHA256SUMS.txt`) доступны на странице **[GitHub Releases](https://github.com/mrfireflygenai/push2text/releases/latest)**:

* **Windows (x64):** `.exe` (NSIS) и `.msi`
* **Linux (amd64):** `.deb` и `.AppImage`
* **Arch Linux (x86_64):** `.pkg.tar.zst` (готовая сборка, установка через `sudo pacman -U`)
* **macOS (Apple Silicon):** `.dmg`

## Ключевые особенности

* **Работает везде (только CPU + ноль сети):** быстро запускается на обычных офисных и бюджетных ПК (школы, клиники, госучреждения, бухгалтерии) без дискретной видеокарты и CUDA, а также в закрытых контурах без интернета. Один автономный установщик — без Python, `ffmpeg` и докачки моделей.
* **Полная приватность и ноль сети:** ноль сетевых запросов, ноль телеметрии и облачных API. Сборка запрещает HTTP/TLS-крейты через [`deny.toml`](deny.toml), WebView защищён CSP `connect-src 'none'`, а для Linux доступен профиль [**AppArmor**](packaging/linux/apparmor-push2text) с `deny network`.
* **Русский и английский в одной модели:** в desktop-сборках используется дообученная модель **GigaAM-Dev от alesha-pro** (не стоковая GigaAM-v4), упакованная в ONNX RNN-T (`encoder.int8.onnx` + `decoder.onnx` + `joint.onnx` через ONNX Runtime, только CPU). Нативная пунктуация, заглавные буквы и смешанная RU/EN-речь без переключения моделей. В мобильных клавиатурах сохранён прежний ONNX CTC-путь.
* **Умная работа со звуком:** детектор речи **Silero VAD (ONNX)** обрезает тишину и разбивает длинную диктовку по паузам.
* **Бережная работа с буфером обмена (текст и картинки):** режимы **Push-to-Talk** и **Toggle** на Windows, macOS и Linux (X11 + Wayland). Сохраняет и восстанавливает **текст и изображения (до 32 МБ)**, а на Windows исключает временную вставку из журнала `Win+V`.
* **Только в трее и тихий автозапуск:** скрытие с панели задач по умолчанию (можно отключить в Настройках), тихий автозапуск с флагом `--minimized` сразу в трей и плавающий оверлей без перехвата фокуса.
* **Умные автозамены и приватная история:** при совпадении правила со всей фразой финальная точка убирается автоматически (плюс чекбокс «Убирать точку в конце» для конца длинных фраз). Локальная история (`0600`) **отключена по умолчанию**.
* **Двуязычный интерфейс:** полная поддержка **русского** и **английского** языков для интерфейса, меню трея и диагностики (`Авто` по локали ОС).
* **Проверенные модели:** desktop-сборки скачивают набор GigaAM-Dev RNN-T ONNX (`encoder.int8.onnx`, `decoder.onnx`, `joint.onnx`, `vocab.txt`, `config.json`; MIT, `Valeriy-P/gigaam-dev-onnx`, собрано из дообученных Dev-весов декодера/joint) с Hugging Face по закреплённой ревизии с обязательной строгой проверкой SHA-256 каждого файла и `silero_vad.onnx` из `snakers4/silero-vad` (MIT) через [`scripts/export_models.py`](scripts/export_models.py). Экспорт ONNX из `ai-sage/GigaAM-v4` для мобильных сборок по-прежнему доступен флагом `--onnx-for-mobile`.

## Модель и скорость на CPU (GigaAM-Dev ONNX RNN-T)

* **Дообученная модель, а не стоковая:** desktop-сборки используют **GigaAM-Dev от alesha-pro** ([`alesha-pro/GigaAM-Dev-GGUF`](https://huggingface.co/alesha-pro/GigaAM-Dev-GGUF), MIT) — дообучение RNN-T-головы GigaAM-v4. Её сильные стороны: **IT/AI-терминология латиницей** (`Claude Code`, `GitHub Actions`, `vLLM`, `VLM`, `Docker`, `Kotlin`, `GPU` и др.), смешанная русско-английская речь в одной модели, нативная пунктуация и заглавные буквы, чистый обычный русский — **без словарей хотвордов, постобработки, облачных API и подписок**.
* **Формат ONNX через ONNX Runtime:** модель работает как **ONNX RNN-T** (`encoder.int8.onnx`, `decoder.onnx`, `joint.onnx`, `vocab.txt`, `config.json`) на CPU через ONNX Runtime с жадным RNN-T-декодером и INT8-энкодером. ONNX-набор собран из оригинального PyTorch-энкодера GigaAM-v4 и **дообученных тензоров декодера/joint, извлечённых из `GigaAM-Dev-Q8_0.gguf` от alesha-pro** ([`Valeriy-P/gigaam-dev-onnx`](https://huggingface.co/Valeriy-P/gigaam-dev-onnx), MIT); это именно Dev-модель, а не стоковая GigaAM-v4.
* **Максимальная скорость на CPU на обычных и старых ПК:** **~30–40x realtime** на типовых офисных CPU и выше на коротких фразах — например, 12,4 с речи распознаны за **354 мс (35,1x)** на Windows, **37–42x** на тестовом Linux — **без GPU, Python, ffmpeg, интернета и AVX-512**. Это делает решение практичным для бюджетных организаций (школы, клиники, госучреждения) и парка старых офисных ПК.
* **Закреплённое и проверенное происхождение:** все пять файлов скачиваются с Hugging Face по закреплённой ревизии с обязательной строгой проверкой SHA-256 при загрузке, запуске и в диагностике; каждый ONNX-граф проходит `validate_onnx_model` (защита от path traversal в external_data) перед загрузкой.

## Архитектура репозитория

```text
push2text/
├── crates/
│   ├── asr-core/        # Ядро ASR: GigaAM-Dev ONNX RNN-T (desktop) + ONNX Silero VAD и мобильный CTC-путь, опциональный GGUF, автозамены
│   ├── asr-ffi/         # UniFFI-биндинги поверх asr-core для Android (Kotlin) и iOS (Swift)
│   └── platform/        # Кроссплатформенные адаптеры: PipeWire/CPAL, хоткеи, буфер обмена (текст + картинки), автозапуск
├── apps/
│   ├── desktop/         # Tauri v2 + React 19 + TypeScript + Tailwind v4 + локальный IPC (--toggle / --minimized)
│   ├── mobile-android/  # Push2Text Клавиатура (Android InputMethodService, Kotlin, без права INTERNET)
│   └── mobile-ios/      # Push2Text Клавиатура (iOS Keyboard Extension + SwiftPM Push2TextCore, RequestsOpenAccess=false)
├── packaging/
│   ├── linux/           # Профиль AppArmor (deny network) для Linux
│   └── arch/            # Пакетирование Arch Linux / AUR (PKGBUILD, .SRCINFO, desktop-файл)
├── scripts/             # Clean-room экспорт моделей и сборка пакетов под Linux / Windows / macOS
├── docs/                # Спецификация продукта и статус проекта
├── deny.toml            # Политика лицензий и запрет сетевых зависимостей
└── SECURITY.md          # Модель угроз и гарантии приватности
```

## Использование на Windows, Linux и macOS

* **Windows (10/11, x64):** автономные установщики `.exe` (NSIS) и `.msi` со встроенными GigaAM-Dev ONNX RNN-T, Silero VAD и `onnxruntime.dll`. Глобальные хоткеи (`GetAsyncKeyState`), вставка (`SendInput`), WASAPI (`cpal`) и тихий автозапуск `HKCU\...\Run` (`--minimized`).
* **Linux (X11 и Wayland):** автономные пакеты `.deb`, `.AppImage` и Arch `.pkg.tar.zst` со встроенными GigaAM-Dev ONNX RNN-T, Silero VAD и ONNX Runtime. На X11 хоткеи и вставка (`Ctrl+V` / `Ctrl+Shift+V` в терминалах) работают «из коробки». На Wayland назначьте глобальный хоткей композитора на `push2text-desktop --toggle` (локальный Unix-сокет `$XDG_RUNTIME_DIR/push2text.sock`, права `0600`) и установите `wl-clipboard` + `ydotool` (или `wtype`).
* **macOS (12+):** образ `.dmg` / `.app` со встроенными GigaAM-Dev ONNX RNN-T, Silero VAD и `libonnxruntime.dylib`. При первом запуске выдайте разрешения **Микрофон** и **Универсальный доступ (Accessibility)**.

## Сборка и проверка приватности

```bash
# 1. Тесты Rust-ядра, GGUF-бэкенда, платформенного слоя и desktop-приложения
cargo test --workspace
cargo test -p asr-core --features gguf
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml

# 2. Загрузка закреплённого GigaAM-Dev ONNX RNN-T + Silero VAD со строгой проверкой SHA-256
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
