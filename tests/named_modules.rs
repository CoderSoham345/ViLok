#![forbid(unsafe_code)]
//! Candidate named modules through the terminal. The language rules themselves
//! are tested in src/engine/module_tests.rs.

use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

const SHOP: [&str; 6] = [
    "--module",
    "goods=modules/goods.vilok",
    "--module",
    "shipping=modules/shipping.vilok",
    "--module",
    "receipt=modules/receipt.vilok",
];

fn vilok(command: &str, entry: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vilok"))
        .arg(command)
        .arg(entry)
        .args(args)
        .output()
        .unwrap()
}

fn shop() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/named-modules/main.vilok")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(not(feature = "candidate-modules"))]
#[test]
fn an_ordinary_build_refuses_modules_and_keeps_its_old_messages() {
    use vilok::engine::{self, Module, ModuleProject};

    for command in ["check", "run", "diagnostics"] {
        let out = vilok(command, &shop(), &SHOP);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert_eq!(
            text(&out.stderr),
            format!("{}\n", engine::MODULES_ARE_OPT_IN)
        );
    }
    // Even an unfinished flag explains the opt-in instead of teaching its form.
    let out = vilok("check", &shop(), &["--module"]);
    assert_eq!(
        text(&out.stderr),
        format!("{}\n", engine::MODULES_ARE_OPT_IN)
    );
    let module = Module {
        name: "money",
        source: "note empty",
    };
    let linked = ModuleProject::new("show 1", Vec::new(), vec![module]);
    assert_eq!(
        linked.check(&Default::default()).err().as_deref(),
        Some(engine::MODULES_ARE_OPT_IN)
    );
    // Recorded from the build before this prototype.
    let number = "Line 1: Write a number like 5, -3 or 2.50, with digits on both sides of the decimal point. No steps ran.";
    for (source, expected) in [
        ("show money.total", number),
        ("set y to 1 + money.total", number),
        (
            "do money.total",
            "Line 1: Unknown task procedure 'money.total'. No steps ran.",
        ),
    ] {
        assert_eq!(engine::check(source).err().as_deref(), Some(expected));
    }
    let help = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(!text(&help.stdout).contains("--module"));
}

#[cfg(feature = "candidate-modules")]
mod opted_in {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };

    const ADD_ONE: &str = "task total using x as number\ngive back x + 1\nend task\n";

    struct Folder(PathBuf);

    impl Folder {
        fn new(files: &[(&str, &str)]) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "vilok-modules-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            for (name, source) in files {
                fs::write(root.join(name), source).unwrap();
            }
            Self(root)
        }

        fn vilok(&self, command: &str, args: &[&str]) -> Output {
            vilok(command, &self.0.join("entry.vilok"), args)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn shop_example_runs_in_either_flag_order() {
        let expected = include_str!("../examples/named-modules/expected-output.txt");
        let expected = expected.replace("\r\n", "\n");
        let reversed: Vec<_> = SHOP.chunks(2).rev().flatten().copied().collect();
        for args in [&SHOP[..], &reversed] {
            let run = vilok("run", &shop(), args);
            assert!(run.status.success(), "{}", text(&run.stderr));
            assert_eq!(text(&run.stdout), expected);
            let check = vilok("check", &shop(), args);
            assert_eq!(
                text(&check.stdout),
                "Check passed. No steps ran.\n\
                 Included module 'goods': \"modules/goods.vilok\"\n\
                 Included module 'receipt': \"modules/receipt.vilok\"\n\
                 Included module 'shipping': \"modules/shipping.vilok\"\n"
            );
            let diagnostics = vilok("diagnostics", &shop(), args);
            assert_eq!(
                text(&diagnostics.stdout),
                "{\"diagnostics\":[],\"passed\":true}\n"
            );
        }
    }

    #[test]
    fn modules_and_task_files_work_together() {
        let folder = Folder::new(&[
            (
                "entry.vilok",
                "set y to twice using 4\nset z to money.total using y\nshow z",
            ),
            (
                "helper.vilok",
                "task twice using x as number\ngive back x * 2\nend task",
            ),
            ("money.vilok", ADD_ONE),
        ]);
        let tasks = ["--tasks", "helper.vilok"];
        let module = ["--module", "money=money.vilok"];
        for args in [[tasks, module].concat(), [module, tasks].concat()] {
            let out = folder.vilok("run", &args);
            assert_eq!(text(&out.stdout), "9\n", "{}", text(&out.stderr));
        }
    }

    #[test]
    fn errors_point_at_the_module_file_and_its_own_line() {
        let folder = Folder::new(&[
            ("entry.vilok", "show 1\n"),
            ("a.vilok", ADD_ONE),
            (
                "b.vilok",
                "\u{feff}note second\r\ntask cost\r\nset y to money.totl using 1\r\ngive back y\r\nend task",
            ),
        ]);
        for args in [
            ["--module", "money=a.vilok", "--module", "trip=b.vilok"],
            ["--module", "trip=b.vilok", "--module", "money=a.vilok"],
        ] {
            let out = folder.vilok("diagnostics", &args);
            assert_eq!(
                text(&out.stdout),
                "{\"diagnostics\":[{\"file\":\"b.vilok\",\"line\":3,\"message\":\"Module 'money' has no task 'totl'. Did you mean 'money.total'?\",\"source\":\"set y to money.totl using 1\"}],\"passed\":false}\n"
            );
            let out = folder.vilok("run", &args);
            assert!(out.stdout.is_empty());
            assert_eq!(
                text(&out.stderr),
                "Line 7: Module 'money' has no task 'totl'. Did you mean 'money.total'? No steps ran.\n\
                 Project line map:\n  1–1: \"entry.vilok\"\n  2–4: \"a.vilok\" (module 'money')\n  5–9: \"b.vilok\" (module 'trip')\n"
                    .replace(
                        "\"entry.vilok\"",
                        &format!("{:?}", folder.0.join("entry.vilok"))
                    )
            );
        }
    }

    #[test]
    fn only_explicit_files_inside_the_folder_are_accepted() {
        let folder = Folder::new(&[
            ("entry.vilok", "show 1"),
            ("a.vilok", ADD_ONE),
            ("notes.txt", ADD_ONE),
            ("big.vilok", &" ".repeat(600_000)),
            ("huge.vilok", &" ".repeat(600_000)),
        ]);
        let absolute = format!("money={}", folder.0.join("a.vilok").display());
        for (args, expected) in [
            (vec!["--module"], "Write a module like"),
            (vec!["--module", "a.vilok"], "Write a module like"),
            (vec!["--module", "money="], "Choose a relative .vilok"),
            (vec!["--module", "money=../a.vilok"], "without '..'"),
            (vec!["--module", &absolute], "Choose a relative .vilok"),
            (
                vec!["--module", "money=notes.txt"],
                "Choose a relative .vilok",
            ),
            (
                vec!["--module", "money=missing.vilok"],
                "Could not locate module 'money' file \"missing.vilok\".",
            ),
            (
                vec!["--module", "money=entry.vilok"],
                "Module 'money' file \"entry.vilok\" has already been selected.",
            ),
            (
                vec!["--module", "money=a.vilok", "--module", "trip=./a.vilok"],
                "Module 'trip' file \"./a.vilok\" has already been selected.",
            ),
            (
                vec!["--tasks", "a.vilok", "--module", "money=a.vilok"],
                "Module 'money' file \"a.vilok\" has already been selected.",
            ),
            (
                vec!["--module", "money=a.vilok", "--module", "money=big.vilok"],
                "Module 'money' was chosen more than once.",
            ),
            (vec!["--module", "Money=a.vilok"], "cannot be a module name"),
            (
                vec!["--module", "a=big.vilok", "--module", "b=huge.vilok"],
                "Combined source budget: 1 MiB",
            ),
        ] {
            let out = folder.vilok("run", &args);
            let why = text(&out.stderr);
            assert!(!out.status.success(), "{args:?}");
            assert!(out.stdout.is_empty(), "{args:?}");
            assert!(why.contains(expected), "{args:?}: {why}");
        }
        // Library groups are taken only in a build that can call the library.
        let out = folder.vilok("run", &["--module", "math=a.vilok"]);
        let why = text(&out.stderr);
        if cfg!(feature = "candidate-library") {
            assert!(!out.status.success());
            assert!(why.contains("built-in library group"), "{why}");
        } else {
            assert!(!why.contains("library"), "{why}");
        }
        let many = ["--module", "money=a.vilok"].repeat(65);
        let why = text(&folder.vilok("run", &many).stderr);
        assert!(why.contains("at most 64 task files and modules"), "{why}");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_folder_is_refused() {
        let outside = Folder::new(&[("a.vilok", ADD_ONE)]);
        let folder = Folder::new(&[("entry.vilok", "show 1")]);
        std::os::unix::fs::symlink(outside.0.join("a.vilok"), folder.0.join("a.vilok")).unwrap();
        let out = folder.vilok("run", &["--module", "money=a.vilok"]);
        assert!(!out.status.success());
        assert!(text(&out.stderr).contains("inside the project folder"));
    }
}
