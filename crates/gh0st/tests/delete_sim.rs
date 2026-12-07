//! Delete in home's menu end to end: the real shell under `--sim`, keys
//! from a script, and a stand-in for the root helper
//! (`GH0ST_STORE_HELPER`). It wants a password as the real one does, then
//! writes the Store engine's state as a remove would. Nothing on the host
//! changes.

use gh0st_core::store::{App, Catalog, Pinned};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Logs each call. No password: exit 10, as the real helper outside its
/// grace. A wrong one: 11. `hunter2`: exit 0 at once, as the helper only
/// queues the job, and the engine's state a moment later, with
/// `$OUTCOME` and `$DETAIL` in it.
const HELPER: &str = r#"#!/bin/sh
read -r pw
echo "helper $* ${pw:-nothing}" >> "$SIM_DIR/log"
case $pw in
    "") exit 10 ;;
    hunter2) ;;
    *) exit 11 ;;
esac
(
    sleep 0.3
    printf 'refreshed=1\nended=2\nop=remove\noutcome=%s\npackages=%s\nfailed=\ndetail=%s\n' \
        "${OUTCOME:-ok}" "$2" "$DETAIL" > "$GH0ST_STORE_STATE/.state"
    mv "$GH0ST_STORE_STATE/.state" "$GH0ST_STORE_STATE/state"
) > /dev/null 2>&1 &
"#;

/// 8 opens the menu on the only app; Delete is its third row.
const MENU: &str = "wait 500\n8\nwait 100\ndown\ndown\nenter\nwait 200\n";

/// 6 held to the end, then time for the password card to arm.
const HOLD: &str = "down 6\nwait 900\nup 6\nwait 900\n";

/// The right password, and time for the engine's state to land.
const RIGHT: &str = "type hunter2\nenter\nwait 1200\n";

struct Sim {
    dir: PathBuf,
}

impl Sim {
    fn new(name: &str) -> Sim {
        let dir = std::env::temp_dir().join(format!("gh0st-del-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let config = dir.join("home/.config/cardputerzero");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("config.json"),
            "{\"gh0st\": {\"lock\": {\"password\": false}}}",
        )
        .unwrap();
        for d in ["frames", "ours", "stock", "icons", "state", "run", "info"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let helper = dir.join("helper");
        std::fs::write(&helper, HELPER).unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
        Sim { dir }
    }

    /// Snake, a stock app the Store installed as the package `snake`.
    fn store_app(name: &str) -> Sim {
        let s = Sim::new(name);
        s.app("stock", "snake", "Snake");
        let pin = || Pinned {
            sha256: "a".repeat(64),
            size: 1,
        };
        let catalog = Catalog {
            date: 1,
            expires: 4_000_000_000,
            about: pin(),
            icons: pin(),
            apps: vec![App {
                package: "snake".into(),
                version: "1.0".into(),
                size: 1,
                sha256: "e".repeat(64),
                title: "Snake".into(),
                ..App::default()
            }],
        };
        std::fs::write(s.dir.join("state/catalog"), catalog.text()).unwrap();
        std::fs::write(
            s.dir.join("state/state"),
            "refreshed=1\nended=1\nop=refresh\noutcome=ok\n",
        )
        .unwrap();
        std::fs::write(
            s.dir.join("info/snake.list"),
            "/usr/share/APPLaunch\n/usr/share/APPLaunch/applications/snake.desktop\n",
        )
        .unwrap();
        s
    }

    /// An app in `folder`, ours or stock, that does nothing.
    fn app(&self, folder: &str, name: &str, label: &str) {
        std::fs::write(
            self.dir.join(folder).join(format!("{name}.desktop")),
            format!("[Desktop Entry]\nType=Application\nName={label}\nExec=/bin/true\n"),
        )
        .unwrap();
    }

    /// Runs the shell over `keys` with more env; returns the helper's log
    /// and the shell's.
    fn run(&self, keys: &str, env: &[(&str, &str)]) -> (String, String) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_gh0st"))
            .args(["shell", "--sim"])
            .arg(self.dir.join("frames"))
            .env("HOME", self.dir.join("home"))
            .env("GH0ST_APPS_OURS", self.dir.join("ours"))
            .env("GH0ST_APPS_STOCK", self.dir.join("stock"))
            .env("GH0ST_ICON_ROOT", self.dir.join("icons"))
            .env("GH0ST_STORE_STATE", self.dir.join("state"))
            .env("GH0ST_STORE_RUN", self.dir.join("run"))
            .env("GH0ST_DPKG_INFO", self.dir.join("info"))
            .env("GH0ST_STORE_HELPER", self.dir.join("helper"))
            .env("SIM_DIR", &self.dir)
            .env("GH0ST_LOG", "debug")
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        {
            use std::io::Write;
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(keys.as_bytes()).unwrap();
        }
        let out = child.wait_with_output().unwrap();
        let log = std::fs::read_to_string(self.dir.join("log")).unwrap_or_default();
        (log, String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

impl Drop for Sim {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_store_app_goes_after_a_held_chip_and_the_password() {
    let s = Sim::store_app("ok");
    let (log, shell) = s.run(&format!("{MENU}{HOLD}{RIGHT}"), &[]);
    assert_eq!(
        log,
        "helper store-remove snake nothing\nhelper store-remove snake hunter2\n",
        "{shell}"
    );
    assert!(shell.contains("toast Deleting Snake\u{2026}"), "{shell}");
    assert!(shell.contains("toast Snake deleted"), "{shell}");
    assert!(!shell.contains("hunter2"), "no password in the log");
}

#[test]
fn a_wrong_password_asks_again_on_the_same_card() {
    let s = Sim::store_app("wrong");
    let wrong = "type nope\nenter\nwait 300\n";
    let (log, shell) = s.run(&format!("{MENU}{HOLD}{wrong}{RIGHT}"), &[]);
    assert!(
        log.ends_with("snake nope\nhelper store-remove snake hunter2\n"),
        "{log}"
    );
    assert!(shell.contains("toast Snake deleted"), "{shell}");
}

/// Esc on the card deletes nothing, and the next Delete asks afresh.
#[test]
fn esc_on_the_password_card_deletes_nothing() {
    let s = Sim::store_app("esc");
    let keys = format!("{MENU}{HOLD}esc\nwait 300\n{MENU}{HOLD}esc\nwait 300\n");
    let (log, shell) = s.run(&keys, &[]);
    assert_eq!(
        log,
        "helper store-remove snake nothing\n".repeat(2),
        "{shell}"
    );
    assert!(!shell.contains("toast Deleting"), "{shell}");
    assert!(!shell.contains("toast Still deleting"), "{shell}");
}

#[test]
fn a_run_that_fails_says_why() {
    let s = Sim::store_app("failed");
    let env = [
        ("OUTCOME", "failed"),
        ("DETAIL", "It would remove udisks2 too"),
    ];
    let (_, shell) = s.run(&format!("{MENU}{HOLD}{RIGHT}"), &env);
    assert!(
        shell.contains("toast Couldn't delete Snake: It would remove udisks2 too"),
        "{shell}"
    );
}

/// Ours, and a stock app the Store didn't install, say why not and ask
/// nothing.
#[test]
fn other_apps_say_why_they_stay() {
    let s = Sim::new("ours");
    s.app("ours", "settings", "Settings");
    let (log, shell) = s.run(MENU, &[]);
    assert!(
        shell.contains("toast Settings comes with Gh0st OS"),
        "{shell}"
    );
    assert!(log.is_empty(), "{log}");
    let s = Sim::new("stock");
    s.app("stock", "tetris", "Tetris");
    let (log, shell) = s.run(MENU, &[]);
    assert!(
        shell.contains("toast Only Store apps can be deleted"),
        "{shell}"
    );
    assert!(log.is_empty(), "{log}");
}
