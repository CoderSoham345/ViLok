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

const EXPENSE_PATH: &str = "examples/apps/expense-tracker.vilok";
const EXPENSE_FEATURES: bool = cfg!(all(
    feature = "candidate-tables",
    feature = "candidate-dictionaries",
    feature = "candidate-library"
));

fn track(input: &str) -> String {
    verify(
        EXPENSE_PATH,
        include_str!("../examples/apps/expense-tracker.vilok"),
        input,
        EXPENSE_FEATURES,
    )
}

#[test]
fn expense_tracker_groups_sorts_and_compares_with_budgets() {
    let output = track(
        "1\nCoffee\nFood\n4.5\n1\nBus pass\ntravel\n12\n1\nLunch\n  food \n11.25\n1\nGum\n\n0.99\n\
         5\nfood\n15\n5\ntravel\n30\n5\nbooks\n20\n6\n8\n",
    );
    if EXPENSE_FEATURES {
        // Food and "  food " are one category, and the largest comes first.
        assert!(output.contains(
            "REPORT\n\
             food 15.75 (54.8%)\n  OVER budget by 0.75 of 15.00\n\
             travel 12.00 (41.8%)\n   18.00 left of 30.00\n\
             other 0.99 (3.4%)\n\
             books 0.00 (0%)\n   20.00 left of 20.00\n\
             Total: 28.74 from 4 expenses\n\
             Largest: Bus pass 12.00\n"
        ));
        assert!(output.ends_with("Goodbye.\n"));
    }
}

#[cfg(all(
    feature = "candidate-tables",
    feature = "candidate-dictionaries",
    feature = "candidate-library"
))]
#[test]
fn expense_tracker_corrects_removes_and_exports() {
    let start = "1\nCoffee\nfood\n4.5\n1\nBus, day pass\ntravel\n12\n1\nGum\n\n0.99\n";
    let output = track(&format!("{start}3\n4\n1.5\n1\n5\n4\n2\nYES\n2\n7\n8\n"));
    assert_eq!(output.matches("Enter an expense number").count(), 2);
    assert!(output.contains("Changed: Coffee from 4.50 to 5.00\n"));
    assert!(output.contains("Removed: Bus, day pass 12.00\n"));
    assert!(output.contains("EXPENSES\n1 Coffee 5.00 in food\n2 Gum 0.99 in other\n"));
    assert!(output.contains("item,category,amount\nCoffee,food,5\nGum,other,0.99\n"));

    // A tie puts the budgeted category first, and a budget spent exactly is not over.
    let tie = track("1\nPen\nschool\n5\n1\nTea\nfood\n5\n5\nfood\n5\n6\n8\n");
    assert!(tie.contains("REPORT\nfood 5.00 (50%)\n   0.00 left of 5.00\nschool 5.00 (50%)\n"));

    // Anything except yes keeps the expense, and 0 goes back.
    let kept = track(&format!("{start}4\n2\nno\n4\n0\n3\n0\n7\n8\n"));
    assert_eq!(kept.matches("Nothing removed.\n").count(), 2);
    assert!(kept.contains("Nothing changed.\n"));
    assert!(kept.contains("Coffee,food,4.5\n\"Bus, day pass\",travel,12\nGum,other,0.99\n"));
}

#[cfg(all(
    feature = "candidate-tables",
    feature = "candidate-dictionaries",
    feature = "candidate-library"
))]
#[test]
fn expense_tracker_asks_again_after_unusable_answers() {
    let long = "x".repeat(41);
    let output = track(&format!(
        "9\n1.5\n1\n   \n{long}\nTea\n{}\nfood\n-5\n0\n0.001\n1000000.01\n1.999\n1.001\n1000000\n2\n8\n",
        "y".repeat(21)
    ));
    assert_eq!(
        output.matches("Enter a whole number from 1 to 8.").count(),
        2
    );
    assert_eq!(output.matches("Enter a description of 1 to 40").count(), 2);
    assert_eq!(output.matches("Enter a category of up to 20").count(), 1);
    assert_eq!(output.matches("Enter an amount from 0.01").count(), 4);
    assert_eq!(output.matches("Use at most two decimal places.").count(), 2);
    assert!(output.contains("\n1 Tea 1000000.00 in food\n"));

    let empty = track("2\n3\n4\n6\n5\nfood\n0\n5\nfood\n-1\n10\n5\nfood\n0\n6\n8\n");
    assert_eq!(empty.matches("No expenses yet.\n").count(), 3);
    assert_eq!(empty.matches("No expenses or budgets yet.\n").count(), 2);
    assert!(empty.contains("There was no budget for food\n"));
    assert!(empty.contains("Budget for food is 10.00\n"));
    assert!(empty.contains("Budget removed for food\n"));
}

#[cfg(all(
    feature = "candidate-tables",
    feature = "candidate-dictionaries",
    feature = "candidate-library"
))]
#[test]
fn full_expense_tracker_stays_inside_the_run_limits() {
    // The longest accepted answers, a different category each time, then one too many.
    let mut input = String::new();
    for number in 10..60 {
        input.push_str(&format!(
            "1\n{}\n{number}{}\n{number}.25\n",
            "é".repeat(40),
            "é".repeat(18)
        ));
    }
    input.push_str("1\n2\n6\n6\n6\n7\n8\n");
    let run = run(EXPENSE_PATH, &input);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let output = String::from_utf8(run.stdout).unwrap();
    assert!(output.contains("The tracker is full at 50 expenses. Remove one first.\n"));
    let total = "Total: 1737.50 from 50 expenses\n";
    assert_eq!(output.matches(total).count(), 3);
}
