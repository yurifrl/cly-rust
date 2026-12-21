use chrono::Utc;

pub fn info(message: impl AsRef<str>) {
    eprintln!("[{}] bragging: {}", Utc::now().format("%Y-%m-%dT%H:%M:%SZ"), message.as_ref());
}

pub fn warn(message: impl AsRef<str>) {
    eprintln!("[{}] bragging: warning: {}", Utc::now().format("%Y-%m-%dT%H:%M:%SZ"), message.as_ref());
}

pub fn error(message: impl AsRef<str>) {
    eprintln!("[{}] bragging: error: {}", Utc::now().format("%Y-%m-%dT%H:%M:%SZ"), message.as_ref());
}
