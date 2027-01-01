//! Starting points that already pass the checklist, so a new app begins safe.

use std::fs;
use std::path::Path;

pub const ABOUT: &str = "list (items the person adds and removes, kept in the browser), \
                         form (fields saved in the browser), page (information only)";

const FILES: [&str; 3] = ["index.html", "style.css", "app.js"];

fn source(name: &str) -> Option<[&'static str; 3]> {
    macro_rules! files {
        ($dir:literal) => {
            [
                include_str!(concat!("../templates/", $dir, "/index.html")),
                include_str!(concat!("../templates/", $dir, "/style.css")),
                include_str!(concat!("../templates/", $dir, "/app.js")),
            ]
        };
    }
    match name {
        "list" => Some(files!("list")),
        "form" => Some(files!("form")),
        "page" => Some(files!("page")),
        _ => None,
    }
}

/// The words of a template, in Persian or English.
fn words(language: &str) -> [(&'static str, &'static str); 13] {
    let fa = language == "fa";
    let pick = |p: &'static str, e: &'static str| if fa { p } else { e };
    [
        ("lang", pick("fa", "en")),
        ("dir", pick("rtl", "ltr")),
        ("title", pick("برنامه‌ی من", "My app")),
        ("item", pick("مورد تازه", "New item")),
        ("add", pick("اضافه کن", "Add")),
        ("empty", pick("هنوز چیزی اضافه نشده.", "Nothing added yet.")),
        ("remove", pick("حذف", "Remove")),
        ("name", pick("نام", "Name")),
        ("message", pick("پیام", "Message")),
        ("send", pick("ثبت", "Save")),
        ("saved", pick("ثبت شد.", "Saved.")),
        ("intro", pick("خوش آمدید.", "Welcome.")),
        ("about", pick("درباره", "About")),
    ]
}

/// Writes a template into the project. Refuses if any of its files is there.
pub fn create(root: &Path, name: &str, language: &str) -> Result<String, String> {
    let files = source(name).ok_or_else(|| format!("no template {name:?}; there are {ABOUT}"))?;
    if let Some(taken) = FILES
        .iter()
        .find(|f| root.join(f).symlink_metadata().is_ok())
    {
        return Err(format!(
            "{taken} is already there; templates are for an empty project"
        ));
    }
    let about_text = if language == "fa" {
        "اینجا توضیح بنویسید."
    } else {
        "Write something here."
    };
    for (file, mut content) in FILES.iter().zip(files.map(str::to_string)) {
        for (key, word) in words(language) {
            content = content.replace(&format!("{{{{{key}}}}}"), word);
        }
        content = content.replace("{{aboutText}}", about_text);
        fs::write(root.join(file), content).map_err(|e| format!("{file}: {e}"))?;
    }
    Ok(format!(
        "Created {}. Now adapt them to the request.",
        FILES.join(", ")
    ))
}
