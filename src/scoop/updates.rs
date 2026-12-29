use std::cmp::Ordering;

use crate::scoop::installed::InstalledApp;
use crate::scoop::scanner::SearchIndex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppUpdate {
    pub name: String,
    pub current_version: String,
    pub latest_version: String,
    pub bucket: String,
}

fn strip_version_prefix_and_build(version: &str) -> (&str, Option<&str>) {
    let trimmed = version.trim();
    let no_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let no_build = no_v.split('+').next().unwrap_or(no_v);
    match no_build.split_once('-') {
        Some((core, pre)) if !pre.is_empty() => (core, Some(pre)),
        Some((core, _)) => (core, None),
        None => (no_build, None),
    }
}

fn cmp_segment(a: &str, b: &str) -> Ordering {
    match (a.parse::<u128>(), b.parse::<u128>()) {
        (Ok(na), Ok(nb)) => na.cmp(&nb),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()),
    }
}

fn cmp_segments(a: &str, b: &str) -> Ordering {
    let mut ia = a.split(['.', '_', '-']);
    let mut ib = b.split(['.', '_', '-']);
    loop {
        match (ia.next(), ib.next()) {
            (Some(sa), Some(sb)) => {
                let ord = cmp_segment(sa, sb);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(sa), None) => {
                if sa.parse::<u128>().ok() == Some(0) {
                    continue;
                }
                return Ordering::Greater;
            }
            (None, Some(sb)) => {
                if sb.parse::<u128>().ok() == Some(0) {
                    continue;
                }
                return Ordering::Less;
            }
            (None, None) => return Ordering::Equal,
        }
    }
}

/// Returns `true` when `candidate` represents a strictly newer Scoop package version than `current`.
///
/// Numeric dot/underscore/hyphen segments compare numerically, release versions rank above
/// prereleases (`1.0.0` > `1.0.0-rc1`), and older/equal versions never produce downgrade prompts.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let cur = current.trim();
    let cand = candidate.trim();
    if cur.is_empty() || cand.is_empty() || cur == cand {
        return false;
    }
    if cur.eq_ignore_ascii_case("unknown") || cand.eq_ignore_ascii_case("unknown") {
        return false;
    }
    let (cur_core, cur_pre) = strip_version_prefix_and_build(cur);
    let (cand_core, cand_pre) = strip_version_prefix_and_build(cand);

    let core_ord = cmp_segments(cand_core, cur_core);
    if core_ord != Ordering::Equal {
        return core_ord == Ordering::Greater;
    }
    match (cand_pre, cur_pre) {
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (None, None) => false,
        (Some(ca), Some(cu)) => cmp_segments(ca, cu) == Ordering::Greater,
    }
}

pub struct UpdatesManager;

impl UpdatesManager {
    pub fn check_updates(installed: &[InstalledApp], index: &SearchIndex) -> Vec<AppUpdate> {
        let mut updates = Vec::new();

        for app in installed {
            if app.is_held() || app.is_failed() {
                continue;
            }

            if let Some(manifest) = index.find_in_bucket(&app.name, app.bucket.as_deref())
                && is_newer_version(&app.version, &manifest.version)
            {
                updates.push(AppUpdate {
                    name: app.name.clone(),
                    current_version: app.version.clone(),
                    latest_version: manifest.version.clone(),
                    bucket: manifest.bucket.clone(),
                });
            }
        }

        updates.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        });
        updates
    }
}
