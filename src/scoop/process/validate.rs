use std::path::Path;

const MAX_SCOOP_NAME_LEN: usize = 128;
const MAX_BUCKET_URL_LEN: usize = 1024;

/// Validates a Scoop package target in either `name` or `bucket/name` form.
pub fn validate_package_spec(spec: &str) -> Result<(), String> {
    if let Some((bucket, name)) = spec.split_once('/') {
        if name.contains('/') {
            return Err("软件包标识最多只能包含一个 '/' (bucket/name)".to_owned());
        }
        validate_scoop_name(bucket)?;
        validate_scoop_name(name)
    } else {
        validate_scoop_name(spec)
    }
}

/// Validates a Scoop package or bucket name against a strict `[A-Za-z0-9._-]` allowlist
/// (must start with an ASCII alphanumeric character to reject CLI flags and dot-segments).
pub fn validate_scoop_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name != name.trim() {
        return Err("名称不能为空或包含首尾空白".to_owned());
    }
    if name.len() > MAX_SCOOP_NAME_LEN {
        return Err(format!("名称长度不能超过 {MAX_SCOOP_NAME_LEN} 个字符"));
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err("名称不能为空".to_owned());
    };
    if !first.is_ascii_alphanumeric() {
        return Err("名称必须以字母或数字开头".to_owned());
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) {
        return Err("名称仅允许包含字母、数字、点 (.)、下划线 (_) 和连字符 (-)".to_owned());
    }
    Ok(())
}

/// Validates a Scoop bucket repository URL (`https://`, `git://`, or an existing safe local directory).
pub fn validate_bucket_url(url: &str) -> Result<(), String> {
    if url.is_empty() || url != url.trim() {
        return Err("仓库地址不能为空或包含首尾空白".to_owned());
    }
    if url.len() > MAX_BUCKET_URL_LEN {
        return Err(format!("仓库地址长度不能超过 {MAX_BUCKET_URL_LEN} 个字符"));
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("仓库地址不能包含空白或控制字符".to_owned());
    }
    const FORBIDDEN_CHARS: &[char] = &[
        '\'', '"', '`', '$', ';', '|', '&', '<', '>', '(', ')', '{', '}', '*', '?', '\u{2018}',
        '\u{2019}', '\u{201A}', '\u{201B}',
    ];
    if url.chars().any(|c| FORBIDDEN_CHARS.contains(&c)) {
        return Err("仓库地址包含不允许的特殊字符".to_owned());
    }

    if let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("git://"))
    {
        if rest.is_empty() || rest.starts_with('/') || rest.starts_with('.') {
            return Err("仓库 URL 缺少有效的主机名".to_owned());
        }
        return Ok(());
    }

    if url.starts_with("http://") {
        return Err(
            "出于安全考虑，不支持明文 http:// 仓库地址，请使用 https:// 或 git://".to_owned(),
        );
    }

    // Reject UNC / Win32 device paths (e.g. \\server\share, //server/share, \\?\UNC\...)
    // before probing the filesystem via `is_dir()`, avoiding SMB auth / hang risks.
    let mut lead = url.chars();
    if matches!(lead.next(), Some('\\' | '/')) && matches!(lead.next(), Some('\\' | '/')) {
        return Err("出于安全考虑，不支持 UNC 或设备路径作为仓库地址".to_owned());
    }

    let path = Path::new(url);
    if !url.starts_with('-') && path.is_absolute() && path.is_dir() {
        return Ok(());
    }

    Err("仓库地址仅支持 https://、git:// 或已存在的本地绝对目录路径".to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScoopOp {
    Install(String),
    Uninstall {
        name: String,
        purge: bool,
    },
    Update(String),
    UpdateAll,
    Hold(String),
    Unhold(String),
    BucketAdd {
        name: String,
        url: Option<String>,
    },
    BucketRm(String),
    BucketUpdate,
    #[cfg(test)]
    Custom(Vec<String>),
}

impl ScoopOp {
    pub fn uninstall(name: impl Into<String>, purge: bool) -> Self {
        Self::Uninstall {
            name: name.into(),
            purge,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        match self {
            ScoopOp::Install(spec) => validate_package_spec(spec),
            ScoopOp::Update(name)
            | ScoopOp::Hold(name)
            | ScoopOp::Unhold(name)
            | ScoopOp::BucketRm(name)
            | ScoopOp::Uninstall { name, .. } => validate_scoop_name(name),
            ScoopOp::BucketAdd { name, url } => {
                validate_scoop_name(name)?;
                if let Some(u) = url {
                    validate_bucket_url(u)?;
                }
                Ok(())
            }
            ScoopOp::UpdateAll | ScoopOp::BucketUpdate => Ok(()),
            #[cfg(test)]
            ScoopOp::Custom(_) => Ok(()),
        }
    }

    pub fn to_args(&self) -> Vec<String> {
        match self {
            ScoopOp::Install(name) => vec!["install".into(), name.clone()],
            ScoopOp::Uninstall { name, purge } => {
                let mut args = vec!["uninstall".into(), name.clone()];
                if *purge {
                    args.push("--purge".into());
                }
                args
            }
            ScoopOp::Update(name) => vec!["update".into(), name.clone()],
            ScoopOp::UpdateAll => vec!["update".into(), "*".into()],
            ScoopOp::Hold(name) => vec!["hold".into(), name.clone()],
            ScoopOp::Unhold(name) => vec!["unhold".into(), name.clone()],
            ScoopOp::BucketAdd { name, url } => {
                let mut args = vec!["bucket".into(), "add".into(), name.clone()];
                if let Some(u) = url {
                    args.push(u.clone());
                }
                args
            }
            ScoopOp::BucketRm(name) => vec!["bucket".into(), "rm".into(), name.clone()],
            ScoopOp::BucketUpdate => vec!["update".into()],
            #[cfg(test)]
            ScoopOp::Custom(args) => args.clone(),
        }
    }

    pub fn display_name(&self) -> String {
        match self {
            ScoopOp::Install(n) => format!("安装 {}", n),
            ScoopOp::Uninstall { name, purge } => {
                if *purge {
                    format!("卸载并清除数据 {}", name)
                } else {
                    format!("卸载 {}", name)
                }
            }
            ScoopOp::Update(n) => format!("更新 {}", n),
            ScoopOp::UpdateAll => "更新全部软件".to_string(),
            ScoopOp::Hold(n) => format!("锁定版本 {}", n),
            ScoopOp::Unhold(n) => format!("解锁版本 {}", n),
            ScoopOp::BucketAdd { name, .. } => format!("添加源 {}", name),
            ScoopOp::BucketRm(name) => format!("移除源 {}", name),
            ScoopOp::BucketUpdate => "同步全部仓库源".to_string(),
            #[cfg(test)]
            ScoopOp::Custom(args) => args.join(" "),
        }
    }
}
