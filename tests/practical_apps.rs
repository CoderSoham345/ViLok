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
    let playground = vilok::web::play::run(source, input, 256 * 1024);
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
    // The biggest mix allowed, with the longest answers: 50 expenses in 10 categories,
    // then 10 more categories that only have a budget.
    let category = |number: usize| format!("{number}{}", "é".repeat(18));
    let mut input = String::new();
    for number in 0..50 {
        let (item, group, price) = ("é".repeat(40), category(10 + number % 10), 10 + number);
        input.push_str(&format!("1\n{item}\n{group}\n{price}.25\n"));
    }
    for number in 20..30 {
        input.push_str(&format!("5\n{}\n100\n", category(number)));
    }
    // One more of anything is refused in words, and what is there stays there.
    input.push_str(&format!("1\n5\n{}\n100\n", category(30)));
    input.push_str("6\n6\n6\n7\n8\n");
    let output = track(&input);
    assert_eq!(
        output
            .matches("The tracker is full at 50 expenses. Remove one first.\n")
            .count(),
        1
    );
    assert_eq!(output.matches("All 20 categories are taken.").count(), 1);
    assert_eq!(output.matches("No budget was set.\n").count(), 1);
    assert_eq!(
        output.matches("Total: 1737.50 from 50 expenses\n").count(),
        3
    );
    assert_eq!(output.matches("   100.00 left of 100.00\n").count(), 30);
    let csv = output.split("item,category,amount\n").nth(1).unwrap();
    assert_eq!(
        csv.lines().take_while(|line| line.starts_with("é")).count(),
        50
    );
}

#[cfg(all(
    feature = "candidate-tables",
    feature = "candidate-dictionaries",
    feature = "candidate-library"
))]
#[test]
fn expense_tracker_limits_expense_and_budget_categories_together() {
    let mut input = String::from("1\nTea\nfood\n2\n5\nfood\n10\n");
    for letter in 'a'..='s' {
        input.push_str(&format!("5\n{letter}\n1\n"));
    }
    // 20 categories: food (an expense AND a budget, so it counts once) and a to s.
    input.push_str("1\nPen\nschool\n"); // refused before it asks for an amount
    input.push_str("5\nschool\n9\n"); // refused
    input.push_str("1\nBun\nfood\n3\n5\na\n4\n"); // categories in use still work
    input.push_str("5\nfood\n0\n1\nPen\nschool\n"); // food still has expenses: refused
    input.push_str("5\na\n0\n1\nPen\nschool\n5\n"); // a is gone, so school fits
    input.push_str("4\n3\nyes\n5\nschool\n9\n"); // removing its only expense frees it again
    input.push_str("6\n8\n");
    let output = track(&input);
    assert_eq!(
        output
            .matches(
                "All 20 categories are taken. Use one you already have, or remove one first.\n"
            )
            .count(),
        3
    );
    assert_eq!(output.matches("Nothing was added.\n").count(), 2);
    assert_eq!(output.matches("No budget was set.\n").count(), 1);
    assert!(output.contains("Added: Bun 3.00 in food\n"));
    assert!(output.contains("Budget for a is 4.00\n"));
    assert!(output.contains("Budget removed for a\n"));
    assert!(output.contains("Added: Pen 5.00 in school\n"));
    assert!(output.contains("Budget for school is 9.00\n"));
    assert!(output.contains("food 5.00 (100%)\n"));
    assert!(output.ends_with("Goodbye.\n"));
}

const INVENTORY_PATH: &str = "examples/apps/inventory-manager.vilok";

fn inventory(input: &str) -> String {
    verify(
        INVENTORY_PATH,
        include_str!("../examples/apps/inventory-manager.vilok"),
        input,
        cfg!(all(
            feature = "candidate-tables",
            feature = "candidate-dictionaries",
            feature = "candidate-library"
        )),
    )
}

#[test]
fn inventory_manager_stable_ids_search_sorting_and_stock_adjustments() {
    let input = concat!(
        // Add 3 items -> stable IDs 1, 2, 3
        "1\nSKU-B\nBolt Pack\nhardware\n10\n4.50\n5\n",
        "1\nSKU-A\nAllen Wrench\ntools\n3\n12.00\n5\n",
        "1\nSKU-C\nCable Ties\nhardware\n25\n2.00\n10\n",
        // Duplicate SKU rejected
        "1\nsku-b\n",
        // Remove ID #2 -> next added item must get stable ID #4 (never reuse #2)
        "5\n2\n",
        "1\nSKU-D\nDuct Tape\nsupplies\n2\n6.00\n4\n",
        // Restock #1 by +5 -> qty 15; sell #4 by -1 -> qty 1; oversell #4 by -5 -> refused
        "4\n1\n5\n",
        "4\n4\n-1\n",
        "4\n4\n-5\n",
        // Search case-insensitively for "hardware"
        "3\nHARDWARE\n",
        // Sort by Name (2), Quantity (3), Line Value (4)
        "2\n2\n",
        "2\n3\n",
        "2\n4\n",
        // Summary report (record state)
        "6\n",
        // Finish
        "9\n",
    );
    let output = inventory(input);
    if cfg!(all(
        feature = "candidate-tables",
        feature = "candidate-dictionaries",
        feature = "candidate-library"
    )) {
        assert!(output.contains("Added # 1 SKU-B Bolt Pack qty 10\n"));
        assert!(output.contains("SKU already exists: sku-b\n"));
        assert!(output.contains("Removed # 2 SKU-A\n"));
        assert!(output.contains("Added # 4 SKU-D Duct Tape qty 2\n"));
        assert!(output.contains("Updated # 1 SKU-B qty: 15\n"));
        assert!(output.contains("Updated # 4 SKU-D qty: 1\n"));
        assert!(output.contains("Cannot sell more than available stock ( 1 ). Stock unchanged.\n"));
        assert!(output.contains("Matches: 2\n"));
        // Verify Name sort order: Bolt Pack -> Cable Ties -> Duct Tape
        let first_inv = output.split("INVENTORY\n").nth(1).unwrap();
        let bolt_pos = first_inv.find("Bolt Pack").unwrap();
        let cable_pos = first_inv.find("Cable Ties").unwrap();
        let duct_pos = first_inv.find("Duct Tape").unwrap();
        assert!(bolt_pos < cable_pos && cable_pos < duct_pos);
        // Verify Quantity sort order: Duct Tape (1) -> Bolt Pack (15) -> Cable Ties (25)
        let qty_inv = output.split("INVENTORY\n").nth(2).unwrap();
        assert!(qty_inv.find("Duct Tape").unwrap() < qty_inv.find("Bolt Pack").unwrap());
        assert!(qty_inv.find("Bolt Pack").unwrap() < qty_inv.find("Cable Ties").unwrap());
        // Verify Line Value sort order: Bolt Pack (67.50) -> Cable Ties (50.00) -> Duct Tape (6.00)
        let val_inv = output.split("INVENTORY\n").nth(3).unwrap();
        assert!(val_inv.find("Bolt Pack").unwrap() < val_inv.find("Cable Ties").unwrap());
        assert!(val_inv.find("Cable Ties").unwrap() < val_inv.find("Duct Tape").unwrap());
        // Summary record checks
        assert!(output.contains("Items: 3\n"));
        assert!(output.contains("Total units: 41\n"));
        assert!(output.contains("Total value: 123.50\n"));
        assert!(output.contains("Low-stock items: 1\n"));
        assert!(output.contains("Next stable ID: 5\n"));
        assert!(output.ends_with("Inventory manager closed.\n"));
    }
}

#[test]
fn inventory_manager_csv_roundtrip_and_atomic_bad_data_rejection() {
    let input = concat!(
        // Start with 1 item (ID #1) and export CSV
        "1\nSKU-1\nWidget\ngeneral\n4\n2.50\n2\n",
        "7\n",
        // Valid CSV restore with stable IDs 10 and 12 -> next stable ID becomes 13
        "8\n",
        "id,sku,name,category,quantity,price,reorder\n",
        "10,SKU-X,Sensor,electronics,8,15.25,3\n",
        "12,SKU-Y,Battery,power,2,5.00,5\n",
        "END\n",
        // Bad restore 1: wrong header / malformed CSV -> must preserve existing 2 items
        "8\n",
        "bad,header\n",
        "1,2\n",
        "END\n",
        // Bad restore 2: non-numeric quantity -> must preserve existing 2 items
        "8\n",
        "id,sku,name,category,quantity,price,reorder\n",
        "20,SKU-Z,Broken,misc,abc,1.00,1\n",
        "END\n",
        // Bad restore 3: negative quantity -> must preserve existing 2 items
        "8\n",
        "id,sku,name,category,quantity,price,reorder\n",
        "20,SKU-Z,Negative,misc,-3,1.00,1\n",
        "END\n",
        // Bad restore 4: duplicate ID -> must preserve existing 2 items
        "8\n",
        "id,sku,name,category,quantity,price,reorder\n",
        "20,SKU-A,One,misc,1,1.00,0\n",
        "20,SKU-B,Two,misc,1,1.00,0\n",
        "END\n",
        // Bad restore 5: duplicate SKU (case-insensitive) -> must preserve existing 2 items
        "8\n",
        "id,sku,name,category,quantity,price,reorder\n",
        "20,SKU-A,One,misc,1,1.00,0\n",
        "21,sku-a,Two,misc,1,1.00,0\n",
        "END\n",
        // Verify summary still reflects the exact 2 restored items & Next stable ID 13
        "6\n",
        "9\n",
    );
    let output = inventory(input);
    if cfg!(all(
        feature = "candidate-tables",
        feature = "candidate-dictionaries",
        feature = "candidate-library"
    )) {
        assert!(output.contains(
            "id,sku,name,category,quantity,price,reorder\n1,SKU-1,Widget,general,4,2.5,2\n"
        ));
        assert!(output.contains("Restored 2 items. Next stable ID: 13\n"));
        assert_eq!(
            output
                .matches("Restore rejected: malformed CSV or invalid column types.\n")
                .count(),
            2
        );
        assert!(
            output
                .contains("Restore rejected: quantity must be a whole number from 0 to 1000000.\n")
        );
        assert!(output.contains("Restore rejected: duplicate ID in CSV.\n"));
        assert!(output.contains("Restore rejected: duplicate SKU in CSV.\n"));
        assert_eq!(output.matches("Existing inventory unchanged.\n").count(), 5);
        // Existing inventory is 100% intact after all 5 rejected restores
        assert!(output.contains("Items: 2\n"));
        assert!(output.contains("Total units: 10\n"));
        assert!(output.contains("Total value: 132.00\n"));
        assert!(output.contains("Low-stock items: 1\n"));
        assert!(output.contains("Next stable ID: 13\n"));
    }
}

#[test]
fn inventory_manager_enforces_id_exhaustion_numeric_caps_and_oversized_paste_drain() {
    let mut input = String::from(concat!(
        // Start with one valid item at max quantity and max price boundary
        "1\nSKU-BIG\nBulk Crate\nwarehouse\n1000000\n1000000\n10\n",
        // Adjusting above max_qty_limit (1000000) is refused without mutating stock
        "4\n1\n1\n",
        // Extreme positive and extreme negative deltas are rejected BEFORE current_qty + delta
        // so they cannot overflow or abort the session
        "4\n1\n9223372036854775807\n",
        "4\n1\n-9223372036854775808\n",
        // Restore with huge ID (9223372036854775807) that would overflow max_id + 1 -> rejected BEFORE touching stock
        "8\n",
        "id,sku,name,category,quantity,price,reorder\n",
        "9223372036854775807,SKU-HUGE,Overflow ID,misc,1,1,0\n",
        "END\n",
        // Restore with ID 1000000001 (above max_id_limit) -> rejected, preserves rows + next_id (2)
        "8\n",
        "id,sku,name,category,quantity,price,reorder\n",
        "1000000001,SKU-OVER,Over ID,misc,1,1,0\n",
        "END\n",
        // Restore with quantity 1000001 (above max_qty_limit) -> rejected, preserves rows + next_id (2)
        "8\n",
        "id,sku,name,category,quantity,price,reorder\n",
        "5,SKU-Q,Over Qty,misc,1000001,1,0\n",
        "END\n",
    ));

    // Oversized paste (260 CSV rows + bare menu-command lines "5" / "1" after line 200 + END):
    // must drain cleanly all the way to END without leaking any line into the menu loop
    input.push_str("8\nid,sku,name,category,quantity,price,reorder\n");
    for i in 1..=210 {
        input.push_str(&format!("{i},SKU-P{i},Item {i},misc,1,1,0\n"));
    }
    input.push_str("5\n1\n");
    for i in 211..=260 {
        input.push_str(&format!("{i},SKU-P{i},Item {i},misc,1,1,0\n"));
    }
    input.push_str("END\n");

    // Verify existing Bulk Crate + next_id 2 survived all 4 rejected restores intact
    input.push_str("6\n");

    // Restore at exact max_id_limit (1000000000) -> succeeds, Next stable ID becomes 1000000001
    input.push_str(concat!(
        "8\n",
        "id,sku,name,category,quantity,price,reorder\n",
        "1000000000,SKU-LAST,Last ID,misc,1000000,1000000,0\n",
        "END\n",
        // Adding another item now hits ID exhaustion cleanly
        "1\n",
        // Summary confirms aggregate value 1000000000000.00 and Next stable ID 1000000001
        "6\n",
        "9\n",
    ));

    let output = inventory(&input);
    if cfg!(all(
        feature = "candidate-tables",
        feature = "candidate-dictionaries",
        feature = "candidate-library"
    )) {
        assert!(output.contains("Quantity cannot exceed 1000000. Stock unchanged.\n"));
        assert_eq!(
            output
                .matches(
                    "Enter a non-zero whole number from -1000000 to 1000000. Stock unchanged.\n"
                )
                .count(),
            2
        );
        assert_eq!(
            output
                .matches("Restore rejected: ID exceeds maximum limit.\n")
                .count(),
            2
        );
        assert!(
            output
                .contains("Restore rejected: quantity must be a whole number from 0 to 1000000.\n")
        );
        assert!(output.contains("Restore rejected: CSV exceeds 50-item limit.\n"));
        assert_eq!(output.matches("Existing inventory unchanged.\n").count(), 4);
        // Oversized paste drained cleanly through END without leaking rows or "5"/"1" to the menu
        assert_eq!(output.matches("Choose a number from 1 to 9.\n").count(), 0);
        assert!(!output.contains("Removed # 1"));
        // First summary: Bulk Crate intact, Total value 1000000000000.00, Next stable ID 2
        assert!(output.contains("Total value: 1000000000000.00\n"));
        assert!(output.contains("Next stable ID: 2\n"));
        // After max_id_limit restore: Next stable ID 1000000001 and Add refuses on ID exhaustion
        assert!(output.contains("Restored 1 items. Next stable ID: 1000000001\n"));
        assert!(output.contains("Cannot add item: stable ID capacity exhausted.\n"));
        assert!(output.contains("Next stable ID: 1000000001\n"));
        assert!(output.ends_with("Inventory manager closed.\n"));
    }
}

#[test]
fn hydrostatic_dam_matches_simpson_force_and_line_of_action() {
    let output = verify(
        "examples/apps/hydrostatic-dam.vilok",
        include_str!("../examples/apps/hydrostatic-dam.vilok"),
        "",
        true,
    );
    assert_eq!(
        output,
        "Force (N): 2547984000\nMoment about base (N m): 55982400000\nLine of action above base (m): 21.97\n"
    );
}
