# TL Studio (Rust)

بازنویسی TL Studio با Rust: یک Agent برنامه‌نویسی سبک که کاربر بدون دانش فنی هم بتواند با آن برنامه‌ی وب بسازد.
نسخه‌ی Go روی برنچ‌های `main` و `dev` باقی است.

**وضعیت:** حافظه‌ی پروژه و هسته‌ی Agent. هنوز رابط گرافیکی ندارد، و Agent هنوز با مدل واقعی آزمایش نشده است.

## اجرا

```sh
cargo build --release
./target/release/tls --root /path/to/project index
./target/release/tls --root /path/to/project callers my_function 2
```

### Agent

```sh
export ANTHROPIC_API_KEY=...   # یا: ant auth login
./target/release/tls --root /path/to/project run "صفحه‌ی ورود اضافه کن"

# هر سرویس سازگار با OpenAI (OpenRouter، DeepSeek، Ollama و ...)
export TL_API_KEY=...
./target/release/tls --root /path/to/project run --provider openai \
  --base-url https://openrouter.ai/api/v1 --model MODEL_ID "..."
```

Agent داخل همان پوشه فایل می‌خواند و تغییر می‌دهد و پیش از اجرای هر دستور اجازه می‌گیرد
(`--allow-commands` اجازه‌گرفتن را خاموش می‌کند). قبل از استفاده روی پروژه‌ی مهم، آن را commit کنید.

اتصال به یک Agent موجود از راه MCP (مثال برای Claude Code):

```sh
claude mcp add tl-memory -- /full/path/to/tls --root /full/path/to/project mcp
```

ابزارها: `find_symbol`، `outline`، `callers`.

زبان‌ها: Rust، Python، TypeScript، TSX، JavaScript، Go.

معماری، بودجه‌ی سبکی و طرح providerها: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)  
نقشه‌ی راه: [docs/ROADMAP.md](docs/ROADMAP.md)
