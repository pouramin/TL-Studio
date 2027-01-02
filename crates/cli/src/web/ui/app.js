"use strict";

const STRINGS = {
  fa: {
    undo: "برگرداندن", redo: "دوباره اعمال کن", settings: "تنظیمات", send: "بفرست", stop: "توقف",
    preview: "پیش‌نمایش", changes: "تغییرات", reload: "تازه‌سازی", openTab: "در برگه‌ی جدید",
    noPreview: "هنوز چیزی برای نمایش نیست. بنویس چه برنامه‌ای می‌خواهی.",
    askTitle: "برای ادامه اجازه لازم است:", allow: "اجازه می‌دهم", allowAlways: "همیشه همین را اجازه بده", deny: "نه",
    askNetwork: "این دستور به اینترنت دسترسی پیدا می‌کند.", askPlain: "این دستور روی کامپیوتر شما اجرا می‌شود.",
    language: "زبان", service: "سرویس هوش مصنوعی", key: "کلید API", model: "مدل",
    loadModels: "فهرست مدل‌ها", close: "بستن", save: "ذخیره",
    keySaved: "کلید ذخیره شده است. برای عوض‌کردن، کلید جدید بنویس.", keyNeeded: "کلید را از سایت همان سرویس بگیر.",
    kept: "ذخیره شد. محل نگه‌داری کلید: ", saved: "ذخیره شد.", loading: "کمی صبر کن…", modelsFound: " مدل پیدا شد. داخل کادر مدل بنویس تا انتخاب کنی.",
    projects: "پروژه‌ها", newProject: "پروژه‌ی جدید", create: "بساز", open: "باز کن",
    choose: "انتخاب پروژه", madeIn: "ساخته می‌شود در: ",
    placeholder: "مثلاً: یک دفترچه‌ی خرج روزانه بساز", working: "در حال کار…",
    done: "✓ انجام شد", stopped: "متوقف شد. اگر فایلی تغییر کرده، با «برگرداندن» برمی‌گردد.",
    notDone: "کار تمام نشد: ", stillFailing: "این بررسی‌ها هنوز رد می‌شوند: ", notVerified: "تغییر انجام شد ولی بررسی نشد: ",
    weakened: "بررسی‌ها گذشتند، ولی همین کار متن آن‌ها را عوض کرده: ", turnLimit: "به سقف تعداد مرحله‌ها رسید.", tokenLimit: "به سقف توکن رسید.",
    checking: "در حال بررسی برنامه…", switched: "سقف مدل قبلی پر شد؛ ادامه با: ", noBackup: "سقف این مدل پر شده و مدل رایگان دیگری آماده نیست. از «مدل‌های رایگان» یک سرویس دیگر وصل کنید.",
    trialPassed: "✓ برنامه در مرورگر امتحان شد و کار کرد", trialFailed: "✗ امتحان برنامه ناموفق بود",
    passed: "✓ ", failed: "✗ ", details: "جزئیات",
    filesChanged: " فایل تغییر کرد", seeChanges: "دیدن تغییرات", added: "جدید", removed: "حذف‌شده", changed: "تغییرکرده",
    undone: "کار قبلی برگردانده شد.", redone: "دوباره اعمال شد.", allowed: "اجازه داده شد: ", denied: "اجازه داده نشد: ",
    publish: "انتشار", publishSteps: "فایل site.zip دانلود شد. برای گذاشتن برنامه روی اینترنت، آن را در صفحه‌ی زیر رها کنید.",
    publishPublic: "هر چه در این فایل است برای همه دیده می‌شود. اطلاعاتی که در مرورگر خود ذخیره کرده‌اید داخل آن نیست.",
    browserCheck: "بررسی در مرورگر", consistency: "هماهنگی بخش‌ها",
    noChanges: "در این گفتگو هنوز فایلی تغییر نکرده.",
    wrongAddress: "این صفحه دیگر معتبر نیست. آدرسی را که برنامه موقع اجرا نشان می‌دهد باز کن.",
    confirmRun: "روی این کامپیوتر محیط محدودی برای اجرا نیست. این دستور با دسترسی کامل اجرا شود؟", runApp: "اجرای برنامه", stopApp: "توقف برنامه",
    offline: "ارتباط با برنامه قطع شد. اگر آن را بسته‌ای، دوباره اجرایش کن.", tokens: " توکن",
    welcomeTitle: "چه برنامه‌ای بسازیم؟", welcomeText: "به زبان خودت توضیح بده. من می‌سازم، بررسی می‌کنم و نشانت می‌دهم.",
    ideas: ["یک دفترچه‌ی خرج روزانه با جمع ماهانه", "یک صفحه‌ی معرفی برای کافه با منو و نشانی", "یک فهرست کارها که بعد از بستن هم بماند"],
    chat: "گفتگو", yourApp: "کار", code: "کد", files: "فایل‌ها", newFile: "فایل جدید", newFolder: "پوشه‌ی جدید", rename: "تغییر نام", delete: "حذف",
    deleteSure: "این فایل حذف شود؟", deleteFolderSure: "این پوشه با همه‌ی محتوایش حذف شود؟", noFiles: "هنوز فایلی نیست.", treeCut: "پروژه بزرگ است و همه‌ی فایل‌ها نشان داده نشده‌اند.",
    pickFile: "یک فایل را از فهرست انتخاب کن یا فایل جدید بساز.", find: "جستجو", fullCheck: "بررسی کامل", agentWorking: "ایجنت مشغول است؛ ویرایش بعد از تمام‌شدن کارش.",
    discardSure: "تغییرات ذخیره‌نشده دور ریخته شود؟", discard: "دور بریز", changedElsewhere: "این فایل بیرون از ویرایشگر تغییر کرده. نسخه‌ی شما جایگزینش شود؟", overwrite: "جایگزین کن",
    terminal: "ترمینال", newTerminal: "ترمینال جدید", shellEnded: "[پوسته بسته شد]", console: "کنسول", problems: "خطاها", panel: "ترمینال، کنسول و خطاها", noProblems: "خطایی پیدا نشد.",
    noConsole: "برنامه‌ی داخل پیش‌نمایش هنوز چیزی ننوشته و خطایی نداده.", fixIt: "ایجنت درستش کند", fixThese: "این خطاها را پیدا و رفع کن:", syntaxError: "اینجا نحو کد درست نیست؛ همین‌جا و کمی قبلش را ببین.", missingHere: "اینجا «$» کم است.",
    checkUpdate: "بررسی به‌روزرسانی", upToDate: "نسخه‌ی تازه‌تری منتشر نشده. نسخه‌ی شما:", newVersion: "نسخه‌ی تازه:",
    accounts: "ورود با حساب", accountsAbout: "به‌جای کلید، با حساب خودتان وارد شوید. این مسیرها هنوز با حساب واقعی در این برنامه آزموده نشده‌اند.", connected: "وصل است", signIn: "ورود", signOut: "خروج", checkSignIn: "بررسی", openSignIn: "صفحه‌ی ورود را باز کنید", finishInBrowser: "در مرورگری که باز شد ورود را تمام کنید، بعد «بررسی» را بزنید.",
    about_chatgpt: "از برنامه‌ی رسمی Codex استفاده می‌کند (به Node.js نیاز دارد، اگر Codex نصب نیست).", "about_claude-account": "از Claude Code رسمی استفاده می‌کند. توجه: شرایط Anthropic استفاده از اشتراک را در برنامه‌های دیگر محدود می‌کند و ممکن است حساب شما به مشکل بخورد. کلید API راه مطمئن است.", "about_gemini-account": "به OAuth Client و پروژه‌ی Google Cloud خودتان نیاز دارد و هزینه به همان پروژه می‌خورد.", google_client: "OAuth client id", google_secret: "OAuth client secret", google_project: "Google Cloud project id",
    decider: "چه کسی سختی کار را تشخیص دهد", byRules: "قاعده‌های ساده‌ی برنامه", byLaya: "Laya (روی همین کامپیوتر)", byJev: "JEV (سرویس TypeSafe)", jevKey: "کلید TypeSafe", jevAbout: "متن درخواست شما برای تصمیم‌گیری به api.typesafe.ai فرستاده می‌شود.", keySaved: "ذخیره شده است", deciding: "پرسیدن از تصمیم‌گیر:", undecided: "جواب نداد، با قاعده‌های ساده ادامه می‌دهیم.", why_asked: "به تشخیص تصمیم‌گیر:",
    toolEnv: "متغیرها، هر خط یکی: NAME=value", testTool: "آزمایش", toolWorks: "کار می‌کند. ابزارها:", addFromList: "افزودن",
    routing: "انتخاب مدل", routingOn: "برای هر کار مدل مناسب را خودکار انتخاب کن", routingAbout: "سؤال و کار کوچک به مدل رایگان، ساختن و تغییر دادن به مدل ارزان. اگر کاری تمام نشود، یک پله بالا می‌رود. بدون هیچ مدل اضافه‌ای تصمیم می‌گیرد.",
    tier_free: "رایگان", tier_cheap: "ارزان", tier_strong: "قوی", about_free: "سؤال‌ها و کارهای کوچک. خالی باشد، هر مدل رایگان آزموده‌شده.", about_cheap: "ساختن و تغییر دادن برنامه.", about_strong: "وقتی مدل قبلی از پس کار برنیامد.",
    anyFree: "هر مدل رایگان", notSet: "تنظیم نشده", pricePerMillion: "قیمت هر یک میلیون توکن به دلار (اگر سرویس هزینه را نمی‌گوید)", budget: "سقف ماهانه به دلار (خالی یعنی بدون سقف)", monthUse: "مصرف این ماه", nothingUsed: "هنوز مصرفی ثبت نشده.", tokensWord: "توکن",
    why_small: "کار کوچک است:", why_work: "کار ساختن است:", why_again: "دفعه‌ی قبل تمام نشد:", why_raised: "مدل قبلی نتوانست، ادامه با:", why_budget: "سقف ماه پر است:",
    view: "نمایش",
    limits: "سقف‌ها و مجوزها", maxTurns: "بیشترین تعداد قدم در هر کار", maxTokens: "بیشترین توکن در هر کار", allowedCommands: "دستورهایی که بدون پرسیدن اجرا می‌شوند (این پروژه)", noneAllowed: "هیچ‌کدام.", textSize: "اندازه‌ی نوشته", small: "کوچک", normal: "معمولی", large: "بزرگ", reveal: "باز کردن پوشه", paletteHold: "نام کار یا فایل…",
    ownAnswer: "پاسخ خودتان", youDecide: "خودت تصمیم بگیر",
    tree: "پوشه‌های پروژه",
    agentTools: "ابزارهای ایجنت", toolsAbout: "سرورهای MCP که ایجنت فقط وقتی لازم شد و با اجازه‌ی شما روشن می‌کند. دستوری که اضافه می‌کنید روی کامپیوتر شما اجرا می‌شود؛ فقط از منبع مطمئن.", addTool: "افزودن ابزار", toolName: "نام (انگلیسی)", toolCommand: "دستور اجرا، مثلاً npx -y package", toolDescription: "به چه کاری می‌آید", notInstalled: "برنامه‌اش نصب نیست",
    noVision: "این مدل عکس نمی‌پذیرد؛ بدون عکس ادامه می‌دهم.",
    renameSymbol: "تغییر نام", renameWhere: "نشانگر را روی یک نام بگذارید.", saveFirst: "اول تغییرها را ذخیره کنید.", renamed: "نام تغییر کرد؛ تعداد فایل: ", renameBySearch: "سرور زبان نداریم؛ موارد را بررسی و جایگزین کنید.",
    chats: "گفتگوها", newChat: "گفتگوی تازه", deleteChat: "حذف گفتگو", deleteChatSure: "این گفتگو برای همیشه حذف شود؟ فایل‌های پروژه دست نمی‌خورند.", attach: "ضمیمه کردن فایل", detach: "برداشتن", attachedFiles: "فایل‌های ضمیمه:", tooBig: "بزرگ‌تر از ۳ مگابایت است",
    merge: "ادغام", mergeSure: "هم اینجا و هم روی سرور تغییرهای تازه هست. ادغام شوند؟", mergeConflicts: "بعضی فایل‌ها در هر دو طرف تغییر کرده‌اند. برای هر کدام تصمیم بگیرید:", mergeReady: "تداخلی نمانده؛ برای پایان ادغام «ثبت» را بزنید.", mergeAbort: "لغو ادغام", keepMine: "مال من", keepTheirs: "مال سرور", askAgent: "از ایجنت بخواه", resolved: "حل شد", resolveTask: "تداخل Git را در این فایل حل کن، تغییرهای مهم هر دو طرف را نگه دار و علامت‌های تداخل را پاک کن:",
    testModel: "آزمایش این مدل", testFree: "آزمایش مدل‌ها", testing: "در حال آزمایش… (تا دو دقیقه)", testPassed: "کار کرد", testFailed: "رد شد:", secondsShort: " ثانیه", noFreeToTest: "مدل رایگان مشخصی ندارد؛ در تنظیمات یک مدل انتخاب و همان‌جا آزمایش کنید.", fallback: "وقتی سقف مدل پر شد، خودکار با مدل رایگان دیگری ادامه بده",
    freeModels: "مدل‌های رایگان", searchProviders: "جستجوی سرویس یا مدل", updateList: "به‌روزرسانی فهرست", updatedAt: "آخرین به‌روزرسانی:", offersOffline: "پایگاه مدل‌ها در دسترس نیست؛ سرویس‌های شناخته‌شده نشان داده می‌شوند.",
    freeCount: "$ مدل رایگان", free: "رایگان", connected: "متصل", connectIt: "اتصال", useIt: "استفاده", pasteKey: "کلید را اینجا بچسبانید", getKey: "گرفتن کلید ↗", getProgram: "دریافت برنامه ↗", openDocs: "رفتن به سایت ↗",
    pickedFree: "یک مدل رایگان انتخاب شد. می‌توانید از فهرست عوضش کنید.", pickModel: "وصل شد. یک مدل از فهرست انتخاب و ذخیره کنید.",
    groupConnected: "متصل‌شده‌ها", groupTier: "دارای سهم رایگان", groupTierWhy: "حساب رایگان بسازید، کلید بگیرید و بچسبانید. سقف و شرایط رایگان را خود سرویس تعیین می‌کند و ممکن است عوض شود.",
    groupLocal: "روی کامپیوتر خودتان", groupLocalWhy: "بدون اینترنت و بدون سقف، ولی رم و پردازنده‌ی قوی می‌خواهد.",
    groupFound: "پیدا شده توسط برنامه (بررسی‌نشده)", groupFoundWhy: "از پایگاه عمومی models.dev. ما این‌ها را بررسی نکرده‌ایم و کد و درخواست‌های شما به سرور آن‌ها فرستاده می‌شود؛ پیش از ثبت‌نام سایتشان را ببینید.",
    foundSure: "این سرویس را بررسی نکرده‌ایم. کد و درخواست‌های شما به این نشانی فرستاده می‌شود. وصل شود؟",
    offerAbout: { openrouter: "یک کلید برای مدل‌های بسیار؛ مدل‌هایی با «:free» هزینه ندارند.", groq: "پاسخ بسیار سریع.", google: "مدل‌های Gemini با سهم رایگان.", cerebras: "پاسخ بسیار سریع.", mistral: "مدل‌های Mistral؛ طرح رایگان برای آزمایش.", nvidia: "مدل‌های متنوع به‌صورت آزمایشی رایگان.", huggingface: "اعتبار رایگان اندک ماهانه.", ollama: "اول Ollama را نصب و یک مدل دانلود کنید.", lmstudio: "اول LM Studio را باز و سرور آن را روشن کنید." },
    searchHold: "جستجو در همه‌ی فایل‌ها", replaceHold: "جایگزین با", replaceAll: "جایگزینی همه", matchCase: "حساس به بزرگی حروف", wholeWord: "فقط کلمه‌ی کامل", regex: "عبارت منظم",
    foundCount: "$1 مورد در $2 فایل", foundCut: "(فهرست کامل نیست؛ جستجو را دقیق‌تر کنید)", foundNone: "چیزی پیدا نشد.", saveFirst: "اول تغییرهای ذخیره‌نشده را ذخیره کنید.",
    replaceSure: "$1 مورد در $2 فایل جایگزین شود؟ با «برگرداندن» قابل بازگشت است.", replaced: "$ مورد جایگزین شد.",
    gitInit: "ساخت مخزن Git", gitNone: "این پروژه هنوز زیر Git نیست. با ساختن مخزن، می‌توانید نسخه‌ها را ثبت کنید.", gitMissing: "Git روی این کامپیوتر نصب نیست. از git-scm.com نصب کنید و برنامه را دوباره باز کنید.",
    newBranch: "شاخه‌ی تازه", pull: "دریافت (Pull)", push: "ارسال (Push)", commitHold: "بنویسید چه تغییری دادید", commit: "ثبت (Commit)", committed: "ثبت شد.", gitDone: "انجام شد.",
    staged: "آماده‌ی ثبت", unstaged: "تغییرها", stage: "افزودن به ثبت", unstage: "کنار گذاشتن از ثبت", stageAll: "همه", unstageAll: "هیچ‌کدام", clean: "تغییری ثبت‌نشده نمانده.", history: "تاریخچه",
    discardChange: "دور ریختن تغییر", discardChangeSure: "تغییرهای ثبت‌نشده‌ی این فایل دور ریخته شود؟ با «برگرداندن» قابل بازگشت است.", discardNewSure: "این فایل تازه حذف شود؟ با «برگرداندن» قابل بازگشت است.",
    commitUnsaved: "بعضی فایل‌ها ذخیره نشده‌اند و در این ثبت نمی‌آیند. ادامه می‌دهید؟", noDiff: "تفاوتی برای نمایش نیست.", secretFile: "این فایل رمز دارد و محتوایش اینجا نشان داده نمی‌شود.",
    whoTitle: "نام شما برای Git", whoWhy: "Git کنار هر ثبت، نام و ایمیل سازنده را می‌نویسد. فقط برای همین پروژه ذخیره می‌شود.", whoName: "نام", whoEmail: "ایمیل",
    noDefinition: "تعریفش پیدا نشد.", confirmServer: "برای پیشنهاد و خطای دقیق‌تر، این برنامه روی پروژه اجرا شود؟ روی این سیستم محیط محصور نداریم، پس با دسترسی شما اجرا می‌شود.", serverOn: "پیشنهاد و خطاها از این برنامه می‌آید", serverHint: "برای پیشنهاد هوشمندتر (نگه دارید)",
    serverMissing: "برای بررسی کامل این زبان، این را در ترمینال نصب کن:", devtools: "ابزار توسعه و دیباگر (F12)", toggleChat: "نمایش یا پنهان‌کردن گفتگو",
    chooseFolder: "انتخاب پوشه از کامپیوتر…", typePath: "یا نشانی پوشه را بنویس", useFolder: "همین پوشه را باز کن", ok: "تأیید", cancel: "انصراف",
    undoSure: "پروژه به قبل از آخرین کار ایجنت برمی‌گردد. تغییرهای دستی بعد از آن هم برداشته می‌شوند («دوباره اعمال کن» آن‌ها را برمی‌گرداند).",
    context: "کانتکست", seconds: "ثانیه", tokensIn: "ورودی", tokensOut: "خروجی", cached: "از کش", total: "مجموع گفتگو", theme: "ظاهر", themeSystem: "مثل سیستم", themeLight: "روشن", themeDark: "تیره",
    enterHint: "Enter برای فرستادن، Shift+Enter خط بعد", recent: "پروژه‌های اخیر",
    desktop: "نمای کامپیوتر", phone: "نمای موبایل", steps: "مرحله",
    tools: { more_tools: "ابزار کمکی", read_file: "خواندن", write_file: "نوشتن", edit_file: "ویرایش", edit_lines: "ویرایش", search: "جستجو",
      list_files: "فهرست فایل‌ها", find_symbol: "پیدا کردن", outline: "مرور", callers: "محل‌های استفاده از", run_command: "اجرای دستور" },
  },
  en: {
    undo: "Undo", redo: "Redo", settings: "Settings", send: "Send", stop: "Stop",
    preview: "Preview", changes: "Changes", reload: "Reload", openTab: "Open in new tab",
    noPreview: "Nothing to show yet. Say what app you want.",
    askTitle: "Permission is needed to go on:", allow: "Allow", allowAlways: "Always allow this one", deny: "No",
    askNetwork: "This command will use the internet.", askPlain: "This command runs on your computer.",
    language: "Language", service: "AI service", key: "API key", model: "Model",
    loadModels: "List models", close: "Close", save: "Save",
    keySaved: "A key is saved. Type a new one to replace it.", keyNeeded: "Get a key from that service's website.",
    kept: "Saved. The key is kept in: ", saved: "Saved.", loading: "One moment…", modelsFound: " models found. Type in the model box to pick one.",
    projects: "Projects", newProject: "New project", create: "Create", open: "Open",
    choose: "Choose a project", madeIn: "Made in: ",
    placeholder: "For example: make a daily expense notebook", working: "Working…",
    done: "✓ Done", stopped: "Stopped. If files changed, Undo brings them back.",
    notDone: "Not finished: ", stillFailing: "These checks still fail: ", notVerified: "Changed, but not checked: ",
    weakened: "The checks pass, but this task changed what they run: ", turnLimit: "The step limit was reached.", tokenLimit: "The token limit was reached.",
    checking: "Checking the app…", switched: "The previous model reached its limit; going on with: ", noBackup: "This model reached its limit and no other free model is ready. Connect another provider under “Free models”.",
    trialPassed: "✓ The app was tried in a browser and worked", trialFailed: "✗ A trial of the app failed",
    passed: "✓ ", failed: "✗ ", details: "Details",
    filesChanged: " files changed", seeChanges: "See changes", added: "new", removed: "removed", changed: "changed",
    undone: "The last task was taken back.", redone: "Put back again.", allowed: "Allowed: ", denied: "Not allowed: ",
    publish: "Publish", publishSteps: "site.zip was downloaded. To put the app online, drop it on the page below.",
    publishPublic: "Everything in the file will be public. What you saved in your own browser is not in it.",
    browserCheck: "browser check", consistency: "parts agree",
    noChanges: "No file has changed in this conversation yet.",
    wrongAddress: "This page is no longer valid. Open the address the program shows when it starts.",
    confirmRun: "This computer has no confinement for commands. Run this one with full access?", runApp: "Run the app", stopApp: "Stop the app",
    offline: "Lost contact with the program. If you closed it, start it again.", tokens: " tokens",
    welcomeTitle: "What shall we build?", welcomeText: "Say it in your own words. I build it, check it and show it to you.",
    ideas: ["A daily expense notebook with a monthly total", "A page for a café with its menu and address", "A to-do list that is still there after closing"],
    chat: "Chat", yourApp: "Work", code: "Code", files: "Files", newFile: "New file", newFolder: "New folder", rename: "Rename", delete: "Delete",
    deleteSure: "Delete this file?", deleteFolderSure: "Delete this folder and everything in it?", noFiles: "No files yet.", treeCut: "The project is large; not every file is listed.",
    pickFile: "Pick a file from the list, or make a new one.", find: "Find", fullCheck: "Full check", agentWorking: "The agent is working; edit when it is done.",
    discardSure: "Throw away the unsaved changes?", discard: "Throw away", changedElsewhere: "This file changed outside the editor. Replace it with yours?", overwrite: "Replace",
    terminal: "Terminal", newTerminal: "New terminal", shellEnded: "[the shell ended]", console: "Console", problems: "Problems", panel: "Terminal, console and problems", noProblems: "No problems found.",
    noConsole: "The app in the preview has printed nothing and broken nothing yet.", fixIt: "Let the agent fix it", fixThese: "Find and fix these errors:", syntaxError: "The syntax is wrong here; look here and just before.", missingHere: "“$” is missing here.",
    checkUpdate: "Check for updates", upToDate: "No newer release. Yours:", newVersion: "New version:",
    accounts: "Sign in with an account", accountsAbout: "Use your own account instead of a key. These paths have not yet been tried with real accounts in this program.", connected: "Connected", signIn: "Sign in", signOut: "Sign out", checkSignIn: "Check", openSignIn: "Open the sign-in page", finishInBrowser: "Finish signing in in the browser that opened, then press Check.",
    about_chatgpt: "Uses the official Codex program (needs Node.js if Codex is not installed).", "about_claude-account": "Uses the official Claude Code. Note: Anthropic's terms limit the use of a subscription in other programs, and your account could be affected. An API key is the safe way.", "about_gemini-account": "Needs your own Google Cloud OAuth client and project, which is billed for the use.", google_client: "OAuth client id", google_secret: "OAuth client secret", google_project: "Google Cloud project id",
    decider: "Who judges how hard a task is", byRules: "The program's simple rules", byLaya: "Laya (on this computer)", byJev: "JEV (TypeSafe service)", jevKey: "TypeSafe key", jevAbout: "The text of your request is sent to api.typesafe.ai to be judged.", keySaved: "Saved", deciding: "Asking", undecided: "No answer, going by the simple rules.", why_asked: "The decision model says:",
    toolEnv: "Variables, one a line: NAME=value", testTool: "Test", toolWorks: "It works. Tools:", addFromList: "Add",
    routing: "Model routing", routingOn: "Choose the right model for each task", routingAbout: "Questions and small things go to a free model, making and changing to a cheap one. A task that is not finished goes one tier up. No extra model is used to decide.",
    tier_free: "Free", tier_cheap: "Cheap", tier_strong: "Strong", about_free: "Questions and small things. Empty means any free model that was tried.", about_cheap: "Making and changing the app.", about_strong: "When the model before could not manage.",
    anyFree: "Any free model", notSet: "Not set", pricePerMillion: "Dollars per million tokens (if the service reports no cost)", budget: "Monthly budget in dollars (empty: none)", monthUse: "Used this month", nothingUsed: "Nothing used yet.", tokensWord: "tokens",
    why_small: "A small task:", why_work: "Making something:", why_again: "Not finished last time:", why_raised: "The last model could not, going on with:", why_budget: "Over the monthly budget:",
    view: "View",
    limits: "Limits and permissions", maxTurns: "Most steps in one task", maxTokens: "Most tokens in one task", allowedCommands: "Commands that run without asking (this project)", noneAllowed: "None.", textSize: "Text size", small: "Small", normal: "Normal", large: "Large", reveal: "Open the folder", paletteHold: "An action or a file…",
    ownAnswer: "Your own answer", youDecide: "You decide",
    tree: "Project folders",
    agentTools: "Agent tools", toolsAbout: "MCP servers the agent starts only when needed and only if you allow. A command you add runs on your computer; use ones you trust.", addTool: "Add a tool", toolName: "Name", toolCommand: "Start command, e.g. npx -y package", toolDescription: "What it is for", notInstalled: "its program is not installed",
    noVision: "This model takes no pictures; going on without them.",
    renameSymbol: "Rename", renameWhere: "Put the cursor on a name.", saveFirst: "Save your changes first.", renamed: "Renamed; files changed: ", renameBySearch: "No language server here; check the matches and replace them.",
    chats: "Chats", newChat: "New chat", deleteChat: "Delete chat", deleteChatSure: "Delete this chat for good? The project's files are not touched.", attach: "Attach a file", detach: "Remove", attachedFiles: "Attached files:", tooBig: "is larger than 3 MB",
    merge: "Merge", mergeSure: "There are new changes both here and on the server. Merge them?", mergeConflicts: "Some files changed on both sides. Decide for each:", mergeReady: "Nothing left to decide; press Commit to finish the merge.", mergeAbort: "Cancel the merge", keepMine: "Keep mine", keepTheirs: "Keep theirs", askAgent: "Ask the agent", resolved: "Resolved", resolveTask: "Resolve the Git conflict in this file, keeping what matters from both sides, and remove the conflict marks:",
    testModel: "Test this model", testFree: "Test models", testing: "Testing… (up to two minutes)", testPassed: "it works", testFailed: "failed:", secondsShort: " s", noFreeToTest: "It names no free model; pick one in Settings and test it there.", fallback: "When a model reaches its limit, go on with another free one",
    freeModels: "Free models", searchProviders: "Search a provider or model", updateList: "Update the list", updatedAt: "Last updated:", offersOffline: "The model database cannot be reached; the providers we know are listed.",
    freeCount: "$ free models", free: "free", connected: "connected", connectIt: "Connect", useIt: "Use", pasteKey: "Paste the key here", getKey: "Get a key ↗", getProgram: "Get the program ↗", openDocs: "Open the site ↗",
    pickedFree: "A free model was chosen. You can change it from the list.", pickModel: "Connected. Pick a model from the list and save.",
    groupConnected: "Connected", groupTier: "With a free allowance", groupTierWhy: "Make a free account, get a key and paste it. The provider sets the limits and terms, and may change them.",
    groupLocal: "On your own computer", groupLocalWhy: "No internet and no limit, but it needs plenty of memory and processor.",
    groupFound: "Found by the program (unchecked)", groupFoundWhy: "From the public database models.dev. We have not checked these, and your code and requests go to their servers; look at their site before signing up.",
    foundSure: "We have not checked this provider. Your code and requests will be sent to this address. Connect?",
    offerAbout: { openrouter: "One key for many models; those ending in “:free” cost nothing.", groq: "Very fast answers.", google: "Gemini models with a free allowance.", cerebras: "Very fast answers.", mistral: "Mistral models; a free plan for trying.", nvidia: "Many models, free for trial.", huggingface: "A small free credit each month.", ollama: "Install Ollama and download a model first.", lmstudio: "Open LM Studio and start its server first." },
    searchHold: "Search all files", replaceHold: "Replace with", replaceAll: "Replace all", matchCase: "Match case", wholeWord: "Whole word", regex: "Regular expression",
    foundCount: "$1 matches in $2 files", foundCut: "(the list is cut; narrow the search)", foundNone: "Nothing found.", saveFirst: "Save your unsaved changes first.",
    replaceSure: "Replace $1 matches in $2 files? “Undo” takes it back.", replaced: "$ matches replaced.",
    gitInit: "Create a Git repository", gitNone: "This project is not under Git yet. With a repository you can commit versions.", gitMissing: "Git is not installed on this computer. Install it from git-scm.com and open the app again.",
    newBranch: "New branch", pull: "Pull", push: "Push", commitHold: "Say what you changed", commit: "Commit", committed: "Committed.", gitDone: "Done.",
    staged: "Staged", unstaged: "Changes", stage: "Stage", unstage: "Unstage", stageAll: "All", unstageAll: "None", clean: "Nothing left to commit.", history: "History",
    discardChange: "Discard change", discardChangeSure: "Discard the uncommitted changes of this file? “Undo” takes it back.", discardNewSure: "Delete this new file? “Undo” takes it back.",
    commitUnsaved: "Some files are not saved and will not be in this commit. Go on?", noDiff: "No difference to show.", secretFile: "This file holds secrets; its content is not shown here.",
    whoTitle: "Your name for Git", whoWhy: "Git writes an author's name and email on every commit. Saved for this project only.", whoName: "Name", whoEmail: "Email",
    noDefinition: "No definition found.", confirmServer: "Run this program on the project for better suggestions and errors? There is no sandbox on this system, so it runs with your access.", serverOn: "Suggestions and errors come from this program", serverHint: "Smarter suggestions (hover)",
    serverMissing: "For a full check of this language, install this in a terminal:", devtools: "Developer tools and debugger (F12)", toggleChat: "Show or hide the chat",
    chooseFolder: "Choose a folder on this computer…", typePath: "Or type the folder's path", useFolder: "Open this folder", ok: "OK", cancel: "Cancel",
    undoSure: "The project goes back to before the agent's last task. Changes made by hand since then go too (Redo brings them back).",
    context: "context", seconds: "s", tokensIn: "in", tokensOut: "out", cached: "cached", total: "this conversation", theme: "Appearance", themeSystem: "Same as system", themeLight: "Light", themeDark: "Dark",
    enterHint: "Enter sends, Shift+Enter starts a new line", recent: "Recent projects",
    desktop: "Computer view", phone: "Phone view", steps: "steps",
    tools: { more_tools: "Extra tool", read_file: "Reading", write_file: "Writing", edit_file: "Editing", edit_lines: "Editing", search: "Searching",
      list_files: "Listing files", find_symbol: "Finding", outline: "Looking through", callers: "Uses of", run_command: "Running" },
  },
};

const $ = (id) => document.getElementById(id);

// The token arrives in the address once and stays in this tab.
if (location.hash.length > 1) {
  sessionStorage.setItem("tl-token", location.hash.slice(1));
  history.replaceState(null, "", location.pathname);
}
const token = sessionStorage.getItem("tl-token") || "";

let lang = navigator.language.startsWith("fa") ? "fa" : "en";
let info = null;
let seen = { epoch: -1, after: 0, version: -1, ask: 0 };
let answerBox = null;
let changes = [];
let events = []; // the conversation, to draw again in another language

const t = (key) => STRINGS[lang][key];

async function api(path, body = {}) {
  const response = await fetch("api/" + path, {
    method: "POST",
    headers: { "X-TL-Token": token },
    body: JSON.stringify(body),
  });
  const data = response.status === 403 ? { error: "403" } : await response.json();
  if (!response.ok) throw new Error(data.error);
  return data;
}

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function applyLanguage() {
  document.documentElement.lang = lang;
  document.documentElement.dir = lang === "fa" ? "rtl" : "ltr";
  document.querySelectorAll("[data-t]").forEach((node) => (node.textContent = t(node.dataset.t)));
  document.querySelectorAll("[data-hold]").forEach((node) => (node.placeholder = t(node.dataset.hold)));
  document.querySelectorAll("[data-title]").forEach((node) => {
    node.title = t(node.dataset.title);
    node.setAttribute("aria-label", node.title);
  });
  $("task").placeholder = t("placeholder");
  $("ideas").replaceChildren(
    ...t("ideas").map((idea) => {
      const button = element("button", "", idea);
      button.type = "button";
      button.onclick = () => {
        $("task").value = idea;
        $("task").focus();
      };
      return button;
    }),
  );
}

const dark = matchMedia("(prefers-color-scheme: dark)");
let theme = "system";
function applyTheme() {
  document.documentElement.dataset.theme = theme === "system" ? (dark.matches ? "dark" : "light") : theme;
  if (typeof themeTerminals === "function") themeTerminals();
}
dark.addEventListener("change", applyTheme);

/* The conversation */

function follows(change) {
  const view = $("scroll");
  const atEnd = view.scrollHeight - view.scrollTop - view.clientHeight < 80;
  change();
  if (atEnd) view.scrollTop = view.scrollHeight;
}

function add(node) {
  follows(() => $("log").append(node));
  return node;
}

/* What the agent did on the way is kept folded, one line per run of steps. */
function step(node) {
  let group = $("log").lastElementChild;
  if (!group || !group.classList.contains("steps")) {
    group = add(element("details", "steps"));
    group.append(element("summary"));
  }
  follows(() => group.append(node));
  const count = group.children.length - 1;
  group.firstChild.textContent = count.toLocaleString(lang) + " " + t("steps") + " · " + node.textContent;
}

const note = (text, kind = "") => add(element("div", "note " + kind, text));

function withDetails(node, text) {
  const details = element("details");
  details.append(element("summary", "", t("details")), element("pre", "", text));
  details.querySelector("pre").dir = "ltr";
  node.append(details);
}

function reasonText(reason) {
  const known = [
    ["still failing: ", "stillFailing"],
    ["changed but not verified: ", "notVerified"],
    ["the checks pass, but this task changed what they run: ", "weakened"],
  ];
  for (const [start, key] of known) {
    if (reason.startsWith(start)) return t(key) + reason.slice(start.length);
  }
  if (reason.startsWith("turn limit")) return t("turnLimit");
  if (reason.startsWith("token limit")) return t("tokenLimit");
  return t("notDone") + reason;
}

/* The model behind the answers, and what they cost. */
let spent = { input: 0, output: 0, cost: 0 };
let lastTurn = null;
const contexts = new Map();

const number = (n) => (n >= 10000 ? (n / 1000).toFixed(n >= 100000 ? 0 : 1) + "k" : String(n));

function drawMeter() {
  const turn = lastTurn;
  $("meter").hidden = !turn;
  if (!turn) return;
  $("meter-model").textContent = turn.model || turn.asked || (info && info.model) || "?";
  const cost = turn.cost === null || turn.cost === undefined ? "" : " · $" + spent.cost.toFixed(4);
  $("meter-numbers").textContent =
    (turn.millis / 1000).toFixed(1) + " " + t("seconds") +
    " · " + t("tokensIn") + " " + number(turn.input) + (turn.cached ? " (" + number(turn.cached) + " " + t("cached") + ")" : "") +
    " · " + t("tokensOut") + " " + number(turn.output) +
    " · " + t("total") + " " + number(spent.input + spent.output) + cost;
  const used = turn.input + turn.output;
  const size = contexts.get(turn.model);
  $("meter-context").hidden = false;
  $("meter-bar").hidden = !size;
  if (size) $("meter-bar").value = Math.min(100, (used / size) * 100);
  $("meter-context-text").textContent =
    t("context") + " " + number(used) + (size ? " / " + number(size) + " (" + Math.round((used / size) * 100) + "%)" : "");
  if (turn.model && !contexts.has(turn.model)) {
    contexts.set(turn.model, null);
    api("model-info", { model: turn.model })
      .then(({ context }) => {
        contexts.set(turn.model, context);
        if (context) drawMeter();
      })
      .catch(() => {});
  }
}

let lastTool = "";

function show(event) {
  if (event.t !== "text" && event.t !== "turn") answerBox = null;
  switch (event.t) {
    case "user": {
      const node = add(element("div", "msg user", event.text));
      node.dir = "auto";
      break;
    }
    case "text":
      if (!answerBox) {
        answerBox = add(element("div", "msg answer"));
        answerBox.source = "";
      }
      answerBox.source += event.text;
      follows(() => answerBox.replaceChildren(markdown(answerBox.source)));
      break;
    case "turn":
      // Servers that name no model: the one switched to, if any.
      lastTurn = { ...event, asked: switchedTo };
      spent.input += event.input;
      spent.output += event.output;
      spent.cost += event.cost || 0;
      if (answerBox) {
        const line = (event.model ? event.model + " · " : "") + (event.millis / 1000).toFixed(1) + "s · ↑" + number(event.input) + " ↓" + number(event.output);
        const meta = element("div", "meta", line);
        meta.dir = "ltr";
        follows(() => answerBox.after(meta));
        answerBox = null;
      }
      drawMeter();
      break;
    case "tool": {
      lastTool = t("tools")[event.name] || event.name;
      const node = element("div", "note", lastTool + " ");
      const detail = element("bdi", "", event.detail);
      detail.dir = "ltr";
      node.append(detail);
      step(node);
      break;
    }
    case "tool_error":
      withDetails(note("✗ " + lastTool, "bad"), event.text);
      break;
    case "checking":
      note(t("checking"));
      break;
    case "check": {
      const node = note(t(event.passed ? "passed" : "failed"), event.passed ? "good" : "bad");
      const known = { "browser check": "browserCheck", "consistency check": "consistency" }[event.label];
      const label = element("bdi", "", known ? t(known) : event.label);
      if (!known) label.dir = "ltr";
      node.append(label);
      if (!event.passed) withDetails(node, event.output);
      break;
    }
    case "trial": {
      const node = note(t(event.passed ? "trialPassed" : "trialFailed"), event.passed ? "good" : "bad");
      const steps = element("pre", "trial", event.steps);
      steps.dir = "auto";
      node.after(steps);
      break;
    }
    case "switched":
      switchedTo = event.model;
      note(t("switched") + event.provider + " · " + event.model);
      break;
    case "routed":
      switchedTo = event.model;
      note(t("why_" + event.why) + " " + t("tier_" + event.tier) + " · " + event.model);
      break;
    case "deciding":
      note(t("deciding") + " " + event.by);
      break;
    case "undecided":
      note(t("undecided") + " " + event.by + ": " + event.error, "bad");
      break;
    case "no_backup":
      note(t("noBackup"), "bad");
      break;
    case "no_vision":
      note(t("noVision"));
      break;
    case "answered":
      note(event.question + " — " + (event.answer || t("youDecide")));
      break;
    case "asked":
      note(t(event.yes ? "allowed" : "denied") + event.command);
      break;
    case "changes": {
      changes = event.files;
      const card = element("div", "card summary");
      card.append(element("p", "", changes.length.toLocaleString(lang) + t("filesChanged")));
      const button = element("button", "btn secondary", t("seeChanges"));
      button.type = "button";
      button.onclick = () => {
        tab("changes");
        view("side");
      };
      card.append(button);
      add(card);
      showChanges();
      break;
    }
    case "end": {
      switchedTo = null;
      const text = event.ok ? t("done") : event.reason === "stopped" ? t("stopped") : reasonText(event.reason);
      note(text, event.ok ? "good" : "bad");
      break;
    }
    case "error": {
      note(event.text, "bad").dir = "auto";
      break;
    }
    case "undo":
    case "redo":
      note(t(event.t === "undo" ? "undone" : "redone"));
      changes = [];
      showChanges();
      break;
  }
}

function draw() {
  $("log").replaceChildren();
  answerBox = null;
  changes = [];
  spent = { input: 0, output: 0, cost: 0 };
  lastTurn = null;
  events.forEach(tryShow);
  drawMeter();
  showChanges();
}

// A damaged saved conversation must not stop the page.
function tryShow(event) {
  try {
    show(event);
  } catch (error) {
    console.warn(error);
  }
}

function showChanges() {
  const pane = $("changes-pane");
  pane.replaceChildren();
  $("change-count").hidden = !changes.length;
  $("change-count").textContent = changes.length.toLocaleString(lang);
  if (!changes.length) {
    pane.append(element("p", "empty", t("noChanges")));
    return;
  }
  for (const file of changes) {
    const box = element("div", "file");
    const title = element("h3");
    const path = element("bdi", "", file.path);
    path.dir = "ltr";
    title.append(path, element("small", "", t(file.kind)));
    const diff = element("pre", "diff");
    diff.dir = "ltr";
    for (const line of file.diff.split("\n")) {
      if (line.startsWith("\\")) continue;
      const kind = line.startsWith("+") ? "add" : line.startsWith("-") ? "remove" : "";
      diff.append(element("span", kind, line || " "));
    }
    box.append(title, diff);
    pane.append(box);
  }
}

/* The app being built */

function appUrl() {
  if (!info || !info.project) return null;
  if (info.dev.url) return info.dev.url;
  return info.hasPage ? info.previewUrl : null;
}

function reloadPreview() {
  const url = appUrl();
  const frame = $("preview");
  frame.hidden = !url;
  $("no-preview").hidden = !!url;
  $("device").hidden = !url;
  $("open-app").hidden = !url;
  $("reload").hidden = !url;
  if (url) {
    frame.src = url;
    $("open-app").href = url;
  } else {
    frame.removeAttribute("src");
  }
}

function tab(name) {
  for (const other of ["preview", "code", "changes", "viewer"]) {
    $("tab-" + other)?.classList.toggle("on", other === name);
    $(other + "-pane").hidden = other !== name;
  }
  $("preview-tools").hidden = name !== "preview";
  $("work").classList.toggle("in-code", name === "code");
  if (name === "code") loadFiles();
}

/* On a narrow screen the conversation and the app take turns. */
function view(name) {
  document.body.dataset.view = name;
  document.querySelectorAll("[data-view]:not(body)").forEach((b) => b.classList.toggle("on", b.dataset.view === name));
}
document.querySelectorAll("#views [data-view]").forEach((b) => (b.onclick = () => view(b.dataset.view)));

/* Settings and projects */

async function refresh() {
  const before = appUrl();
  info = await api("info");
  const other = info.lang && info.lang !== lang;
  if (other) lang = info.lang;
  theme = info.theme || "system";
  applyTheme();
  applyLanguage();
  if (other) draw();
  if (other && typeof redrawIde === "function") redrawIde();
  // What the program says itself should be in the language the page shows.
  if (!info.lang) await api("settings", { lang }).catch(() => {});
  $("project-name-label").textContent = info.project ? info.project.name : t("choose");
  $("undo").disabled = !info.canUndo || info.busy;
  $("redo").disabled = !info.canRedo || info.busy;
  $("publish").hidden = !info.canPublish;
  $("dev").hidden = !info.dev.available;
  $("dev").textContent = t(info.dev.running ? "stopApp" : "runApp");
  $("dev").title = info.dev.available || "";
  $("devtools").hidden = !info.desktop;
  editorBusy(info.busy);
  if (appUrl() !== before || !$("preview").src) reloadPreview();
  showChanges();
  drawChats();
  if (typeof loadFiles === "function") loadFiles();
}

function fillProviders() {
  const select = $("provider");
  select.replaceChildren(
    ...info.providers.map((p) => {
      const option = element("option", "", p.name + (p.connected ? " ✓" : ""));
      option.value = p.id;
      return option;
    }),
  );
  select.value = info.provider || info.providers[0].id;
  providerChosen();
}

function providerChosen() {
  const provider = info.providers.find((p) => p.id === $("provider").value);
  $("key-row").hidden = !provider.needsKey;
  $("key").value = "";
  $("key-hint").textContent = t(provider.connected ? "keySaved" : "keyNeeded");
  $("model").value = (provider.id === info.provider && info.model) || provider.model || "";
  showModels([]);
}

function showModels(models) {
  const typed = $("model").dataset.filter || "";
  const list = $("models");
  list.replaceChildren(
    ...models
      .filter((m) => m.toLowerCase().includes(typed))
      // The free ones first.
      .sort((a, b) => freeModels.has(b) - freeModels.has(a))
      .slice(0, 200)
      .map((m) => {
        const button = element("button", "", m);
        if (freeModels.has(m)) button.append(element("span", "badge good-badge", t("free")));
        button.type = "button";
        button.onclick = () => {
          $("model").value = m;
          list.hidden = true;
        };
        return button;
      }),
  );
  list.hidden = !list.children.length;
}
let models = [];
let switchedTo = null;
let shownProject = null;

function outcomeText(model, result) {
  const seconds = result.seconds.toLocaleString(lang) + t("secondsShort");
  return result.passed ? "✓ " + model + " — " + t("testPassed") + " (" + seconds + ")" : "✗ " + model + " — " + t("testFailed") + " " + result.reason;
}
let freeModels = new Set();

function openSettings() {
  $("lang").value = lang;
  $("theme").value = theme;
  delete $("model").dataset.filter;
  models = [];
  freeModels = new Set();
  $("fallback").checked = info.fallback;
  $("settings-note").textContent = "";
  fillProviders();
  $("settings").showModal();
}

function openProjects() {
  $("project-note").textContent = "";
  $("project-name").value = "";
  const where = element("bdi", "", info.projectsDir || "");
  where.dir = "ltr";
  $("projects-dir").replaceChildren(t("madeIn"), where);
  $("recent").replaceChildren(
    ...info.projects.map((p) => {
      const button = element("button", "btn secondary", p.name);
      button.type = "button";
      button.title = p.path;
      button.onclick = () => openProject({ path: p.path });
      return button;
    }),
  );
  $("recent-block").hidden = !info.projects.length;
  $("projects").showModal();
}

async function openProject(body) {
  try {
    await api("project", body);
    $("projects").close();
    await refresh();
    reloadPreview();
  } catch (error) {
    $("project-note").textContent = error.message;
  }
}

/* Wiring */

const failed = (error) => note(error.message, "bad");

$("composer").onsubmit = async (e) => {
  e.preventDefault();
  const text = $("task").value.trim();
  if (!text) return;
  if (!info.project) return openProjects();
  if (!info.provider) return openSettings();
  try {
    await api("task", { text: withAttached(text) });
    $("task").value = "";
    attached = [];
    drawAttached();
  } catch (error) {
    failed(error);
  }
};
$("task").onkeydown = (e) => {
  if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
    e.preventDefault();
    $("composer").requestSubmit();
  }
};
/* Not window.confirm: some desktop webviews do not show it. */
function ask(question, detail, title = t("askTitle"), yes = t("allow")) {
  $("confirm-title").textContent = title;
  $("confirm-yes").textContent = yes;
  $("confirm-question").textContent = question;
  $("confirm-detail").textContent = detail;
  $("confirm").returnValue = "";
  $("confirm").showModal();
  return new Promise((answer) => {
    $("confirm").onclose = () => answer($("confirm").returnValue === "yes");
  });
}
$("stop").onclick = () => api("stop").catch(failed);
$("undo").onclick = async () => {
  if (await ask(t("undoSure"), "", t("undo"), t("undo"))) api("undo").catch(failed);
};
$("redo").onclick = () => api("redo").catch(failed);
$("dev").onclick = async () => {
  try {
    const start = !info.dev.running;
    const { confirm: script } = await api("dev", { start });
    if (script !== undefined && await ask(t("confirmRun"), script)) {
      await api("dev", { start, confirmed: true });
    }
  } catch (error) {
    failed(error);
  }
};
$("reload").onclick = reloadPreview;
$("publish").onclick = async () => {
  const response = await fetch("api/publish", { method: "POST", headers: { "X-TL-Token": token } });
  if (!response.ok) return failed(new Error((await response.json()).error));
  const link = element("a");
  link.href = URL.createObjectURL(await response.blob());
  link.download = "site.zip";
  link.click();
  URL.revokeObjectURL(link.href);
  $("published").showModal();
};
$("tab-preview").onclick = () => tab("preview");
$("tab-changes").onclick = () => tab("changes");
$("settings-button").onclick = openSettings;
$("project-button").onclick = openProjects;
$("provider").onchange = providerChosen;
$("lang").onchange = async () => {
  await api("settings", { lang: $("lang").value });
  await refresh();
  providerChosen();
};
$("load-models").onclick = async () => {
  $("settings-note").textContent = t("loading");
  try {
    const listed = await api("models", { provider: $("provider").value, key: $("key").value });
    models = listed.models;
    freeModels = new Set(listed.free);
    delete $("model").dataset.filter;
    showModels(models);
    $("settings-note").textContent = models.length.toLocaleString(lang) + t("modelsFound");
  } catch (error) {
    $("settings-note").textContent = error.message;
  }
};
$("fallback").onchange = async () => {
  await api("settings", { fallback: $("fallback").checked ? "on" : "off" }).catch(failed);
  await refresh().catch(failed);
};
$("test-model").onclick = async () => {
  const provider = $("provider").value;
  const model = $("model").value.trim();
  $("settings-note").textContent = t("testing");
  $("test-model").disabled = true;
  try {
    // The key typed but not yet saved is saved first: the test uses the saved one.
    if ($("key").value.trim()) {
      await api("connect", { provider, key: $("key").value, model });
      $("key").value = "";
      await refresh();
    }
    $("settings-note").textContent = outcomeText(model, await api("trial", { provider, model }));
  } catch (error) {
    $("settings-note").textContent = error.message;
  }
  $("test-model").disabled = false;
};
$("model").oninput = () => {
  $("model").dataset.filter = $("model").value.trim().toLowerCase();
  showModels(models);
};
$("theme").onchange = async () => {
  theme = $("theme").value;
  applyTheme();
  await api("settings", { theme }).catch(failed);
};
for (const button of document.querySelectorAll("[data-device]")) {
  button.onclick = () => {
    document.querySelectorAll("[data-device]").forEach((b) => b.classList.toggle("on", b === button));
    $("preview-pane").classList.toggle("phone", button.dataset.device === "phone");
  };
}
$("settings-form").onsubmit = async (e) => {
  e.preventDefault();
  $("settings-note").textContent = t("loading");
  try {
    const { kept } = await api("connect", { provider: $("provider").value, key: $("key").value, model: $("model").value.trim() });
    $("key").value = "";
    await refresh();
    if (kept) {
      // Where a secret went is worth reading before the window closes.
      $("settings-note").textContent = t("kept") + kept;
    } else {
      $("settings").close();
    }
  } catch (error) {
    $("settings-note").textContent = error.message;
  }
};
$("project-form").onsubmit = (e) => {
  e.preventDefault();
  openProject({ new: $("project-name").value });
};
$("open-path").onclick = () => openProject({ path: $("project-path").value });
document.querySelectorAll("[data-close]").forEach((b) => (b.onclick = () => b.closest("dialog").close()));
for (const [id, answer] of [["ask-yes", "yes"], ["ask-always", "always"], ["ask-no", "no"]]) {
  $(id).onclick = () => api("answer", { id: seen.ask, answer }).catch(failed);
}

// A question of the agent's, answered with a press or in the person's words.
function showQuestion(question) {
  const box = $("question");
  box.hidden = !question;
  if (!question || box.dataset.id === String(question.id)) return;
  box.dataset.id = question.id;
  $("question-text").textContent = question.text;
  $("question-answer").value = "";
  $("question-options").replaceChildren(
    ...question.options.map((option) => {
      const button = element("button", "btn secondary small", option);
      button.type = "button";
      button.dir = "auto";
      button.onclick = () => reply(option);
      return button;
    }),
  );
}

const reply = (answer) => api("reply", { id: Number($("question").dataset.id), answer }).catch(failed);
$("question").onsubmit = (e) => {
  e.preventDefault();
  if ($("question-answer").value.trim()) reply($("question-answer").value);
};
$("question-skip").onclick = () => reply("");

/* Following what happens */

async function follow() {
  let lost = false;
  let changedOnDisk = false;
  for (;;) {
    try {
      const news = await api("events", seen);
      lost = false;
      if (news.epoch !== seen.epoch) {
        events = [];
        draw();
        // Another chat of the same project keeps what is open.
        if (seen.epoch !== -1 && news.project !== shownProject) forgetProject();
        shownProject = news.project;
        changedOnDisk = true;
      }
      events.push(...news.events);
      news.events.forEach(tryShow);
      if (news.events.some((e) => ["end", "undo", "redo"].includes(e.t))) changedOnDisk = true;
      const newer = news.version !== seen.version || news.epoch !== seen.epoch;
      seen = { epoch: news.epoch, after: news.from + news.events.length, version: news.version, ask: (news.ask || news.question)?.id || 0 };
      showQuestion(news.question);
      $("ask").hidden = !news.ask;
      if (news.ask) {
        $("ask-command").textContent = news.ask.command;
        $("ask-why").textContent = t(news.ask.command.endsWith("network)") ? "askNetwork" : "askPlain");
      }
      $("stop").hidden = $("working").hidden = !news.busy;
      $("send").disabled = news.busy;
      if (newer) await refresh();
      if (changedOnDisk) {
        reloadPreview();
        loadFiles();
        reloadBuffers();
        toolsStale();
        if (!$("panel").hidden) loadProblems();
      }
      changedOnDisk = false;
    } catch (error) {
      if (!lost) note(t(error.message === "403" ? "wrongAddress" : "offline"), "bad");
      lost = true;
      await new Promise((done) => setTimeout(done, 2000));
    }
  }
}

// ide.js, which comes after this script, must be there first.
addEventListener("DOMContentLoaded", async () => {
  applyTheme();
  applyLanguage();
  try {
    await refresh();
    if (!info.provider) openSettings();
    else if (!info.project) openProjects();
  } catch (error) {
    note(error.message, "bad");
  }
  follow();
});
