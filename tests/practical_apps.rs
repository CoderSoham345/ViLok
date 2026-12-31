#![forbid(unsafe_code)]
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

const WATER_PATH: &str = "examples/apps/water-meter-report.vilok";
const PARCEL_PATH: &str = "examples/apps/parcel-dispatch-planner.vilok";

fn run(path: &str, input: &str) -> Output {
    let mut process = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .args(["run", path])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    process
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    process.wait_with_output().unwrap()
}

fn verify(path: &str, source: &str, input: &str, enabled: bool) -> String {
    let checked = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .args(["check", path])
        .output()
        .unwrap();
    let native = run(path, input);
    let playground = vilok::web::play::run(source, input, 16 * 1024);
    if enabled {
        assert!(
            checked.status.success(),
            "{}",
            String::from_utf8_lossy(&checked.stderr)
        );
        assert!(
            native.status.success(),
            "{}",
            String::from_utf8_lossy(&native.stderr)
        );
        assert!(playground.ok, "{}", playground.message);
        assert_eq!(native.stdout, playground.output);
    } else {
        assert!(!checked.status.success());
        assert!(!native.status.success());
        assert!(native.stdout.is_empty());
        assert!(!playground.ok);
        assert!(playground.output.is_empty());
    }
    String::from_utf8(native.stdout).unwrap()
}

#[test]
fn water_report_retries_decreasing_meter_and_uses_exact_daily_totals() {
    let output = verify(
        WATER_PATH,
        include_str!("../examples/apps/water-meter-report.vilok"),
        "-1\n100\n-1\n1000\n999\n1075\n1195\n1195\n1290\n1410\n1480\n1575\n",
        cfg!(feature = "candidate-tables"),
    );
    if cfg!(feature = "candidate-tables") {
        assert!(output.contains("Enter a target between 1 and 1000000."));
        assert!(output.contains("Enter a nonnegative reading"));
        assert!(output.contains("Reading cannot decrease"));
        assert!(output.contains("Day 2 used: 120 L; above target: 20 L"));
        assert!(output.contains("Day 3 used: 0 L; above target: 0 L"));
        assert!(output.contains("Day 5 used: 120 L; above target: 20 L"));
        assert!(output.contains("Total litres: 575\n"));
        assert!(output.contains("Average litres per day: 82.14\n"));
        assert!(output.contains("Median daily litres: 95\n"));
        assert!(output.contains("Peak day: 2 used: 120 L\n"));
        assert!(output.contains("Days above target: 2\n"));
        assert!(output.contains("Remaining weekly allowance: 125 L\n"));
    }
}

#[cfg(feature = "candidate-tables")]
#[test]
fn water_report_handles_zero_use_and_week_above_target() {
    let zero = run(WATER_PATH, "100\n0\n0\n0\n0\n0\n0\n0\n0\n");
    assert!(zero.status.success());
    let output = String::from_utf8(zero.stdout).unwrap();
    assert!(output.contains("Total litres: 0\n"));
    assert!(output.contains("Peak day: 1 used: 0 L\n"));
    assert!(output.contains("Every day met the chosen target."));

    let over = run(WATER_PATH, "100\n0\n0\n200\n300\n400\n500\n600\n701\n");
    assert!(over.status.success());
    let output = String::from_utf8(over.stdout).unwrap();
    assert!(output.contains("Weekly target exceeded by: 1 L"));
    assert!(output.contains("Days above target: 2\n"));
}

#[test]
fn parcel_manifest_respects_capacity_and_groups_destinations() {
    let output = verify(
        PARCEL_PATH,
        include_str!("../examples/apps/parcel-dispatch-planner.vilok"),
        "10\n2.5\n5\n   \neast\n-1\n2.5\nwest\n8\neast\n1.25\nnorth\n6.25\nwest\n0.5\n",
        cfg!(all(
            feature = "candidate-tables",
            feature = "candidate-dictionaries"
        )),
    );
    if cfg!(all(
        feature = "candidate-tables",
        feature = "candidate-dictionaries"
    )) {
        assert!(output.contains("Enter a whole number between 1 and 20."));
        assert!(output.contains("Enter a nonempty destination."));
        assert!(output.contains("Enter weight between 0.01 and 100000."));
        assert!(output.contains("Parcel 2 west 8 kg: deferred"));
        assert!(output.contains("Parcel 4 north 6.25 kg: loaded"));
        assert!(output.contains("Parcel 5 west 0.5 kg: deferred"));
        assert!(output.contains("east parcels: 2 kg: 3.75\nnorth parcels: 1 kg: 6.25"));
        assert!(!output.contains("west parcels:"));
        assert!(output.contains("Loaded parcels: 3\nLoaded kilograms: 10\n"));
        assert!(output.contains("Deferred parcels: 2\nDeferred kilograms: 8.5\n"));
        assert!(output.contains("Remaining capacity: 0 kg\nCapacity used: 100 %\n"));
    }
}

#[cfg(all(feature = "candidate-tables", feature = "candidate-dictionaries"))]
#[test]
fn parcel_manifest_handles_no_accepted_parcels_and_partial_capacity() {
    let none = run(PARCEL_PATH, "1\n1\neast\n2\n");
    assert!(none.status.success());
    let output = String::from_utf8(none.stdout).unwrap();
    assert!(output.contains("No parcels loaded."));
    assert!(output.contains("Deferred parcels: 1\nDeferred kilograms: 2\n"));
    assert!(output.contains("Capacity used: 0 %\n"));

    let partial = run(PARCEL_PATH, "3\n1\neast\n1\n");
    assert!(partial.status.success());
    let output = String::from_utf8(partial.stdout).unwrap();
    assert!(output.contains("Remaining capacity: 2 kg\nCapacity used: 33.33 %\n"));
}
