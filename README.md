# TL Studio (Rust)

بازنویسی TL Studio با Rust: یک Agent برنامه‌نویسی سبک که کاربر بدون دانش فنی هم بتواند با آن برنامه‌ی وب بسازد.
نسخه‌ی Go روی برنچ‌های `main` و `dev` باقی است.

**وضعیت:** نسخه‌ی آزمایشی: حافظه‌ی پروژه، Agent خط فرمان، رابط وب (فارسی و انگلیسی) و برنامه‌ی دسکتاپ. نصب‌کننده‌ها بدون امضا و در CI ساخته می‌شوند.

**برای کاربر:** [راهنمای نصب و استفاده](docs/USER_GUIDE.md).

## اجرا

```sh
cargo build --release
./target/release/tls --root /path/to/project index
./target/release/tls --root /path/to/project callers my_function 2
```

### رابط وب

```sh
./target/release/tls web
```

مرورگر باز می‌شود (اجرای `tls` بدون دستور هم همین کار را می‌کند). سرویس و کلید را در «تنظیمات» وصل کنید،
یک پروژه بسازید و بنویسید چه برنامه‌ای می‌خواهید. پیش‌نمایش، تغییرات، اجازه‌ها و برگرداندن در همان صفحه است.

### Agent خط فرمان

```sh
./target/release/tls providers                 # چه سرویس‌هایی می‌شود وصل کرد
./target/release/tls connect openrouter        # کلید پرسیده می‌شود و در keychain می‌ماند
./target/release/tls models openrouter claude
./target/release/tls connect openrouter --model MODEL_ID
./target/release/tls --root /path/to/project chat
./target/release/tls --root /path/to/project run "صفحه‌ی ورود اضافه کن"
./target/release/tls --root /path/to/project run --continue "دکمه را سبز کن"
./target/release/tls --root /path/to/project publish site.zip
```

Agent داخل همان پوشه فایل می‌خواند و تغییر می‌دهد. پیش از هر کار از پروژه نسخه می‌گیرد
(`tls undo` برمی‌گرداند)، و تا build و test رد می‌شوند کار را تمام‌شده اعلام نمی‌کند (`tls check`).
دستورها روی Linux و macOS در sandbox اجرا می‌شوند و فقط برای دسترسی به شبکه اجازه می‌خواهند؛
روی Windows برای هر دستور. `--allow-commands` اجازه‌گرفتن را خاموش می‌کند.
گفتگوها در پوشه‌ی تنظیمات خود برنامه ذخیره می‌شوند، نه در پروژه.

اتصال به یک Agent موجود از راه MCP (مثال برای Claude Code):

```sh
claude mcp add tl-memory -- /full/path/to/tls --root /full/path/to/project mcp
```

ابزارها: `find_symbol`، `outline`، `callers`.

زبان‌ها: Rust، Python، TypeScript، TSX، JavaScript، Go، Java، PHP، C (و C# و Ruby با `--features csharp,ruby`).

`tls problems` تناقض‌های بین بخش‌های پروژه را فهرست می‌کند و `tls deps PATH` وابستگی‌های یک فایل را.

معماری، بودجه‌ی سبکی و طرح providerها: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)  
نقشه‌ی راه: [docs/ROADMAP.md](docs/ROADMAP.md)  
رنگ‌بندی و ظاهر: [docs/DESIGN.md](docs/DESIGN.md)
