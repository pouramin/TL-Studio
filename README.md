# TL Studio (Rust)

بازنویسی TL Studio با Rust: یک Agent برنامه‌نویسی سبک که کاربر بدون دانش فنی هم بتواند با آن برنامه‌ی وب بسازد.
نسخه‌ی Go روی برنچ‌های `main` و `dev` باقی است.

**وضعیت:** حافظه‌ی پروژه و Agent خط فرمان. هنوز رابط گرافیکی ندارد.

## اجرا

```sh
cargo build --release
./target/release/tls --root /path/to/project index
./target/release/tls --root /path/to/project callers my_function 2
```

### Agent

```sh
./target/release/tls providers                 # چه سرویس‌هایی می‌شود وصل کرد
./target/release/tls connect openrouter        # کلید پرسیده می‌شود و در keychain می‌ماند
./target/release/tls models openrouter claude
./target/release/tls connect openrouter --model MODEL_ID
./target/release/tls --root /path/to/project chat
./target/release/tls --root /path/to/project run "صفحه‌ی ورود اضافه کن"
./target/release/tls --root /path/to/project run --continue "دکمه را سبز کن"
```

Agent داخل همان پوشه فایل می‌خواند و تغییر می‌دهد. پیش از هر کار از پروژه نسخه می‌گیرد
(`tls undo` برمی‌گرداند)، و تا build و test رد می‌شوند کار را تمام‌شده اعلام نمی‌کند (`tls check`).
دستورها روی Linux و macOS در sandbox اجرا می‌شوند و فقط برای دسترسی به شبکه اجازه می‌خواهند؛
روی Windows برای هر دستور. `--allow-commands` اجازه‌گرفتن را خاموش می‌کند.
گفتگوها در `.tlstudio/sessions` همان پروژه ذخیره می‌شوند.

اتصال به یک Agent موجود از راه MCP (مثال برای Claude Code):

```sh
claude mcp add tl-memory -- /full/path/to/tls --root /full/path/to/project mcp
```

ابزارها: `find_symbol`، `outline`، `callers`.

زبان‌ها: Rust، Python، TypeScript، TSX، JavaScript، Go.

معماری، بودجه‌ی سبکی و طرح providerها: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)  
نقشه‌ی راه: [docs/ROADMAP.md](docs/ROADMAP.md)
