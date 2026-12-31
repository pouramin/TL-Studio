# TL Studio (Rust)

بازنویسی TL Studio با Rust: یک Agent برنامه‌نویسی سبک که کاربر بدون دانش فنی هم بتواند با آن برنامه‌ی وب بسازد.
نسخه‌ی Go روی برنچ‌های `main` و `dev` باقی است.

**وضعیت:** مرحله‌ی ۱، حافظه‌ی پروژه. هنوز Agent و رابط کاربری ندارد.

## اجرا

```sh
cargo build --release
./target/release/tls --root /path/to/project index
./target/release/tls --root /path/to/project callers my_function 2
```

اتصال به یک Agent موجود از راه MCP (مثال برای Claude Code):

```sh
claude mcp add tl-memory -- /full/path/to/tls --root /full/path/to/project mcp
```

ابزارها: `find_symbol`، `outline`، `callers`.

زبان‌ها: Rust، Python، TypeScript، TSX، JavaScript، Go.

معماری، بودجه‌ی سبکی و طرح providerها: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
