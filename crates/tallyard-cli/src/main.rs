//! A line-oriented front end for the ledger.
//!
//! Reads a session script from a file named on the command line, or from
//! standard input, and applies it to a fresh ledger. It exists so a chart and
//! a run of entries can be replayed without writing Rust, which is how the
//! worked examples in `docs/` are checked.
//!
//! The script is deliberately dumb: one command per line, `#` starts a
//! comment, blank lines are ignored. Every command that changes anything
//! prints what it did, so two runs of the same script produce byte-identical
//! output.

use std::io::Read;
use std::process::ExitCode;

use tallyard::core::{AccountId, AccountKind, Currency, LedgerError, Money, Reference};
use tallyard::period::PeriodCode;
use tallyard::Ledger;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let script = match read_script(&arguments) {
        Ok(script) => script,
        Err(message) => {
            eprintln!("tallyard: {message}");
            return ExitCode::from(2);
        }
    };
    match run(&script) {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Err(report) => {
            eprintln!("tallyard: {report}");
            ExitCode::FAILURE
        }
    }
}

fn read_script(arguments: &[String]) -> Result<String, String> {
    match arguments.len() {
        0 => {
            let mut text = String::new();
            std::io::stdin()
                .read_to_string(&mut text)
                .map_err(|error| format!("cannot read standard input: {error}"))?;
            Ok(text)
        }
        1 => std::fs::read_to_string(&arguments[0])
            .map_err(|error| format!("cannot read {}: {error}", arguments[0])),
        _ => Err("usage: tallyard [script]".to_string()),
    }
}

/// Apply a whole script and hand back everything it printed.
fn run(script: &str) -> Result<String, String> {
    let mut ledger: Option<Ledger> = None;
    let mut output = String::new();

    for (number, raw) in script.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        if let Err(error) = apply(&mut ledger, &words, &mut output) {
            return Err(format!("line {}: {error}", number + 1));
        }
    }
    Ok(output)
}

fn apply(slot: &mut Option<Ledger>, words: &[&str], output: &mut String) -> Result<(), String> {
    let command = words[0];
    let rest = &words[1..];

    if command == "start" {
        let code = period(rest.first().copied().unwrap_or_default())?;
        *slot = Some(Ledger::new(code));
        output.push_str(&format!("started {code}\n"));
        return Ok(());
    }

    let ledger = slot
        .as_mut()
        .ok_or_else(|| "the script must open with a start command".to_string())?;

    match command {
        "open" => {
            let [code, kind, currency, name @ ..] = rest else {
                return Err("usage: open CODE KIND CURRENCY NAME...".to_string());
            };
            let kind = AccountKind::parse(kind).map_err(text)?;
            let currency = Currency::parse(currency).map_err(text)?;
            let id = ledger
                .open_account(code, &name.join(" "), kind, currency)
                .map_err(text)?;
            output.push_str(&format!("opened {id} {code}\n"));
        }
        "rule" => {
            let [name, debit, credit, memo @ ..] = rest else {
                return Err("usage: rule NAME DEBIT CREDIT MEMO...".to_string());
            };
            ledger
                .define_rule(name, debit, credit, &memo.join(" "))
                .map_err(text)?;
            output.push_str(&format!("rule {name} {debit} {credit}\n"));
        }
        "post" => {
            let [rule, amount, code, memo @ ..] = rest else {
                return Err("usage: post RULE AMOUNT PERIOD MEMO...".to_string());
            };
            let amount = money(amount)?;
            let id = ledger
                .post_rule(rule, amount, &memo.join(" "), period(code)?, None)
                .map_err(text)?;
            output.push_str(&format!("posted {id} {amount}\n"));
        }
        "post-ref" => {
            let [rule, amount, code, reference, memo @ ..] = rest else {
                return Err("usage: post-ref RULE AMOUNT PERIOD REFERENCE MEMO...".to_string());
            };
            let amount = money(amount)?;
            let reference = Reference::new(reference).map_err(text)?;
            let id = ledger
                .post_rule(
                    rule,
                    amount,
                    &memo.join(" "),
                    period(code)?,
                    Some(reference),
                )
                .map_err(text)?;
            output.push_str(&format!("posted {id} {amount}\n"));
        }
        "hold" => {
            let [account, amount] = rest else {
                return Err("usage: hold CODE AMOUNT".to_string());
            };
            let id = account_id(ledger, account)?;
            let amount = money(amount)?;
            let hold = ledger.place_hold(id, amount, None).map_err(text)?;
            output.push_str(&format!("held {hold} {amount}\n"));
        }
        "available" => {
            let [account] = rest else {
                return Err("usage: available CODE".to_string());
            };
            let id = account_id(ledger, account)?;
            let view = ledger.available(id).map_err(text)?;
            output.push_str(&format!(
                "available {account} {} of {}\n",
                view.available(),
                view.balance()
            ));
        }
        "next-period" => {
            let code = ledger.open_next_period().map_err(text)?;
            output.push_str(&format!("opened {code}\n"));
        }
        "close" => {
            let [code] = rest else {
                return Err("usage: close PERIOD".to_string());
            };
            let code = period(code)?;
            ledger.close_period(code).map_err(text)?;
            output.push_str(&format!("closed {code}\n"));
        }
        "trial" => {
            let trial = ledger.trial_balance().map_err(text)?;
            output.push_str(&trial.render());
            output.push('\n');
        }
        "digest" => {
            output.push_str(&format!("digest {}\n", ledger.digest().short()));
        }
        "check" => {
            ledger.check().map_err(text)?;
            output.push_str("check ok\n");
        }
        other => return Err(format!("unknown command {other:?}")),
    }
    Ok(())
}

/// Amounts are written the way the ledger prints them, `USD 12.34`, which the
/// splitter has already broken in two. Rejoining is simpler than teaching the
/// splitter about quoting.
fn money(amount: &str) -> Result<Money, String> {
    match amount.split_once(':') {
        Some((code, value)) => {
            let currency = Currency::parse(code).map_err(text)?;
            Money::parse_in(value, currency).map_err(text)
        }
        None => Err(format!("amount {amount:?} is not CODE:VALUE")),
    }
}

fn account_id(ledger: &Ledger, code: &str) -> Result<AccountId, String> {
    ledger
        .chart()
        .by_code_text(code)
        .map(|account| account.id())
        .ok_or_else(|| format!("no account {code}"))
}

fn period(code: &str) -> Result<PeriodCode, String> {
    PeriodCode::parse(code).map_err(text)
}

fn text(error: LedgerError) -> String {
    error.to_string()
}
