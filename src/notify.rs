//! Desktop notifications about the signed-in user's own open pull requests: checks that
//! failed, and reviews by other people.

use crate::{git::Result, github};
use std::collections::HashSet;

/// What GitDesk saw of one of the user's open pull requests.
pub struct Watched {
    pub pr: github::PullRequest,
    /// The checks that failed on its newest commit.
    pub failed: Vec<String>,
    /// Its reviews by other people: id, author and state.
    pub reviews: Vec<(String, String, String)>,
}

/// Looks at the open pull requests the signed-in user opened in `slug`.
pub fn look(session: &github::Session, slug: &str) -> Result<Vec<Watched>> {
    let (login, _) = github::profile(session)?;
    github::pull_requests(session, slug)?
        .into_iter()
        .filter(|pr| pr.author.eq_ignore_ascii_case(&login))
        .map(|pr| {
            let failed = github::failed(&github::checks(session, slug, &pr.sha)?);
            let reviews = github::reviews(session, slug, &pr.number)?
                .into_iter()
                .filter(|(_, author, state)| {
                    !author.eq_ignore_ascii_case(&login)
                        && matches!(state.as_str(), "APPROVED" | "CHANGES_REQUESTED" | "COMMENTED")
                })
                .collect();
            Ok(Watched { pr, failed, reviews })
        })
        .collect()
}

/// A title and a line for each thing that is new since `seen` was last updated. The first
/// look at a repository only fills `seen`, so that nothing old is announced.
pub fn news(watched: &[Watched], seen: &mut HashSet<String>, first: bool) -> Vec<(String, String)> {
    let mut news = Vec::new();
    for Watched { pr, failed, reviews } in watched {
        if !failed.is_empty() && seen.insert(format!("failed {}", pr.sha)) {
            news.push((
                format!("Checks failed on #{}", pr.number),
                format!("{}: {}", pr.title, failed.join(", ")),
            ));
        }
        for (id, author, state) in reviews {
            if seen.insert(format!("review {id}")) {
                let did = match state.as_str() {
                    "APPROVED" => "approved",
                    "CHANGES_REQUESTED" => "requested changes on",
                    _ => "commented on",
                };
                news.push((format!("{author} {did} #{}", pr.number), pr.title.clone()));
            }
        }
    }
    if first { Vec::new() } else { news }
}

/// Shows a notification from GitDesk.
#[cfg(windows)]
pub fn show(title: &str, body: &str) -> Result<()> {
    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
        core::HSTRING,
    };
    // Windows shows notifications only from an app it knows by name. The installer's Start
    // menu entry names GitDesk; this names it for a copy that was never installed.
    let app = format!(r"Software\Classes\AppUserModelId\{}", crate::APP_ID);
    crate::set_user_registry(&app, Some("DisplayName"), "GitDesk")?;
    let escape = |text: &str| {
        text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
    };
    let toast = format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escape(title),
        escape(body)
    );
    let failed = |error: windows::core::Error| format!("Windows did not show the notification. {error}");
    let document = XmlDocument::new().map_err(failed)?;
    document.LoadXml(&HSTRING::from(toast)).map_err(failed)?;
    let toast = ToastNotification::CreateToastNotification(&document).map_err(failed)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(crate::APP_ID))
        .and_then(|notifier| notifier.Show(&toast))
        .map_err(failed)
}

/// Shows a notification from GitDesk.
/// shortcut: macOS names Script Editor as the sender, since `osascript` sends it; send it
/// through UNUserNotificationCenter once the app is signed.
#[cfg(target_os = "macos")]
pub fn show(title: &str, body: &str) -> Result<()> {
    let quote = |text: &str| format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""));
    let script = format!(
        "display notification {} with title \"GitDesk\" subtitle {}",
        quote(body),
        quote(title)
    );
    run(std::process::Command::new("osascript").args(["-e", &script]))
}

/// Shows a notification from GitDesk.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn show(title: &str, body: &str) -> Result<()> {
    run(std::process::Command::new("notify-send").args(["--app-name=GitDesk", "--", title, body]))
}

#[cfg(unix)]
fn run(command: &mut std::process::Command) -> Result<()> {
    let status = command
        .status()
        .map_err(|error| format!("Could not show the notification. {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("Could not show the notification.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_new_is_announced_and_nothing_on_the_first_look() {
        let pr = github::PullRequest {
            number: "7".into(),
            title: "Add export".into(),
            sha: "abc".into(),
            ..Default::default()
        };
        let review = |id: &str, state: &str| (id.to_owned(), "octo".to_owned(), state.to_owned());
        let mut watched = vec![Watched {
            pr: pr.clone(),
            failed: vec!["build".into()],
            reviews: vec![review("1", "COMMENTED")],
        }];
        let mut seen = HashSet::new();
        assert!(news(&watched, &mut seen, true).is_empty());
        assert!(news(&watched, &mut seen, false).is_empty());
        watched[0].reviews.push(review("2", "APPROVED"));
        watched[0].failed.push("lint".into());
        assert_eq!(news(&watched, &mut seen, false), [("octo approved #7".to_owned(), "Add export".to_owned())]);
        // A new commit that fails again is news.
        watched[0].pr.sha = "def".into();
        assert_eq!(
            news(&watched, &mut seen, false),
            [("Checks failed on #7".to_owned(), "Add export: build, lint".to_owned())]
        );
    }
}
