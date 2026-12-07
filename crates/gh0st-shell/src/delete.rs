//! Delete in home's menu: a Store app, removed by the Store's engine as
//! the Store's own Delete does. The shell asks `gh0st-helper store-remove`,
//! with the user's password on its card when the helper wants it, and the
//! engine's state says how the run ended. No I/O here: the shell runs the
//! helper and reads the files.

use gh0st_core::store::{Catalog, Outcome, State};

/// A Store app to delete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// Its desktop file, as home and the tasks name it.
    pub file: String,
    pub name: String,
    pub package: String,
    /// It runs now: it closes once the helper takes the delete.
    pub open: bool,
}

/// The catalog's package whose `.desktop` is `stem`. M5's registry rarely
/// names the stem, so `owner` reads it from dpkg's file list.
pub fn package_of(
    catalog: &Catalog,
    stem: &str,
    owner: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    catalog
        .apps
        .iter()
        .filter(|a| a.desktop.is_empty() || a.desktop == stem)
        .find(|a| owner(a.package.as_str()).as_deref() == Some(stem))
        .map(|a| a.package.clone())
}

/// What the helper's exit means, by its codes (`gh0st/src/helper.rs`).
#[derive(Debug, PartialEq, Eq)]
pub enum Said {
    /// The engine has the job.
    Taken,
    /// It wants the password, `wrong` after a refused one.
    Password {
        wrong: bool,
    },
    /// Too many wrong passwords: wait this many seconds.
    Locked(u64),
    Failed(String),
}

pub fn said(code: Option<i32>, out: &str) -> Said {
    match code {
        Some(0) => Said::Taken,
        Some(10) => Said::Password { wrong: false },
        Some(11) => Said::Password { wrong: true },
        Some(12) => Said::Locked(
            out.lines()
                .find_map(|l| l.trim().strip_prefix("gh0st-helper: locked "))
                .and_then(|n| n.trim().parse().ok())
                .unwrap_or(0),
        ),
        _ => Said::Failed(failure(out)),
    }
}

/// The helper's last line, or why pkexec refused.
fn failure(out: &str) -> String {
    if out.contains("Not authorized") || out.contains("dismissed") || out.contains("polkit") {
        return "Not allowed: polkit rule missing".into();
    }
    out.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().trim_start_matches("gh0st-helper: ").to_string())
        .unwrap_or_else(|| "Failed".into())
}

/// A delete under way: asked of the helper, then run by the engine.
#[derive(Debug)]
pub struct Deleting {
    pub target: Target,
    /// The engine's state as the delete began: the next one for this
    /// package is ours.
    before: State,
    /// The helper took it: the engine has it now.
    pub taken: bool,
    /// Esc on the password while the helper had it: an answer still on its
    /// way ends the delete, unless it was taken.
    pub cancelled: bool,
}

impl Deleting {
    pub fn new(target: Target, before: State) -> Deleting {
        Deleting {
            target,
            before,
            taken: false,
            cancelled: false,
        }
    }

    /// What to say once the engine's state `now` shows this delete ended.
    pub fn ended(&self, now: &State) -> Option<String> {
        if !self.taken
            || *now == self.before
            || now.op != "remove"
            || now.packages.first() != Some(&self.target.package)
        {
            return None;
        }
        let name = &self.target.name;
        Some(match now.outcome {
            Outcome::Ok => format!("{name} deleted"),
            Outcome::Locked => "Another install is running. Try again soon".into(),
            _ if now.detail.is_empty() => format!("Couldn't delete {name}"),
            _ => format!("Couldn't delete {name}: {}", now.detail),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gh0st_core::store::App;

    fn catalog(apps: &[(&str, &str)]) -> Catalog {
        Catalog {
            apps: apps
                .iter()
                .map(|(package, desktop)| App {
                    package: package.to_string(),
                    desktop: desktop.to_string(),
                    ..App::default()
                })
                .collect(),
            ..Catalog::default()
        }
    }

    #[test]
    fn the_package_is_the_one_whose_file_list_holds_the_stem() {
        let c = catalog(&[("acidzero", ""), ("zsnake", ""), ("weather", "forecast")]);
        let owner = |p: &str| match p {
            "zsnake" => Some("snake".to_string()),
            "weather" => Some("forecast".to_string()),
            _ => None,
        };
        assert_eq!(package_of(&c, "snake", owner), Some("zsnake".into()));
        assert_eq!(package_of(&c, "forecast", owner), Some("weather".into()));
        assert_eq!(package_of(&c, "settings", owner), None, "not the Store's");
        // The catalog names another stem: its file list isn't read.
        let c = catalog(&[("zsnake", "snake2")]);
        assert_eq!(package_of(&c, "snake", owner), None);
    }

    #[test]
    fn the_helper_s_codes_become_what_the_card_does() {
        assert_eq!(said(Some(0), ""), Said::Taken);
        assert_eq!(said(Some(10), ""), Said::Password { wrong: false });
        assert_eq!(said(Some(11), ""), Said::Password { wrong: true });
        assert_eq!(
            said(Some(12), "gh0st-helper: locked 40\n"),
            Said::Locked(40)
        );
        assert_eq!(
            said(Some(1), "gh0st-helper: an install is running\n"),
            Said::Failed("an install is running".into())
        );
        assert_eq!(
            said(
                Some(126),
                "Error executing command as another user: Not authorized\n"
            ),
            Said::Failed("Not allowed: polkit rule missing".into())
        );
        assert_eq!(said(None, ""), Said::Failed("Failed".into()));
    }

    fn state(op: &str, outcome: Outcome, package: &str, ended: u64, detail: &str) -> State {
        State {
            ended,
            op: op.into(),
            outcome,
            packages: vec![package.into()],
            detail: detail.into(),
            ..State::default()
        }
    }

    fn deleting(before: State) -> Deleting {
        let mut d = Deleting::new(
            Target {
                file: "snake.desktop".into(),
                name: "Snake".into(),
                package: "zsnake".into(),
                open: false,
            },
            before,
        );
        d.taken = true;
        d
    }

    #[test]
    fn only_the_engine_s_next_run_for_the_package_ends_it() {
        let before = state("install", Outcome::Ok, "acidzero", 100, "");
        let d = deleting(before.clone());
        assert_eq!(d.ended(&before), None, "nothing new");
        assert_eq!(
            d.ended(&state("install", Outcome::Ok, "zsnake", 120, "")),
            None
        );
        assert_eq!(
            d.ended(&state("remove", Outcome::Ok, "acidzero", 120, "")),
            None
        );
        assert_eq!(
            d.ended(&state("remove", Outcome::Ok, "zsnake", 120, "")),
            Some("Snake deleted".into())
        );
        let mut asked = deleting(before);
        asked.taken = false;
        assert_eq!(
            asked.ended(&state("remove", Outcome::Ok, "zsnake", 120, "")),
            None,
            "not before the helper took it"
        );
    }

    #[test]
    fn a_failed_run_says_why() {
        let d = deleting(State::default());
        assert_eq!(
            d.ended(&state(
                "remove",
                Outcome::Failed,
                "zsnake",
                5,
                "It would remove libsdl2 too"
            )),
            Some("Couldn't delete Snake: It would remove libsdl2 too".into())
        );
        assert_eq!(
            d.ended(&state("remove", Outcome::Failed, "zsnake", 5, "")),
            Some("Couldn't delete Snake".into())
        );
        assert_eq!(
            d.ended(&state("remove", Outcome::Locked, "zsnake", 5, "")),
            Some("Another install is running. Try again soon".into())
        );
    }

    /// A delete that failed the same way twice still ends: the second
    /// run's time differs.
    #[test]
    fn the_same_failure_again_is_a_new_run() {
        let before = state("remove", Outcome::Failed, "zsnake", 100, "x");
        let d = deleting(before);
        assert!(
            d.ended(&state("remove", Outcome::Failed, "zsnake", 130, "x"))
                .is_some()
        );
    }
}
