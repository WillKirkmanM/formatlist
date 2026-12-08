use clap::Parser;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    version,
    about = "Present tab-separated records as aligned, labelled property lists."
)]
struct Cli {
    #[arg(
        value_name = "INPUT",
        help = "Input file; omit or use - for standard input"
    )]
    input: Option<PathBuf>,

    #[arg(
        long = "field",
        value_name = "NAME",
        help = "Select a property; repeat to set the output order"
    )]
    fields: Vec<String>,
}

fn format_records(input: &str, fields: &[String]) -> Result<String, String> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut lines = input.lines();
    let header = lines
        .next()
        .ok_or("input is empty; expected property names")?;
    let names: Vec<&str> = header.split('\t').collect();
    let mut seen = HashSet::new();

    for (index, name) in names.iter().enumerate() {
        if name.is_empty() {
            return Err(format!("line 1: property name {} is empty", index + 1));
        }
        if !seen.insert(*name) {
            return Err(format!("line 1: duplicate property name {name:?}"));
        }
    }

    let selected: Vec<usize> = if fields.is_empty() {
        (0..names.len()).collect()
    } else {
        fields
            .iter()
            .map(|field| {
                names
                    .iter()
                    .position(|name| *name == field)
                    .ok_or_else(|| format!("unknown selected field {field:?}"))
            })
            .collect::<Result<_, _>>()?
    };
    let width = selected
        .iter()
        .map(|&index| names[index].chars().count())
        .max()
        .unwrap_or(0);
    let mut output = String::new();

    for (record_index, line) in lines.enumerate() {
        let values: Vec<&str> = line.split('\t').collect();
        if values.len() != names.len() {
            return Err(format!(
                "line {}: expected {} fields, found {}",
                record_index + 2,
                names.len(),
                values.len()
            ));
        }
        if record_index > 0 {
            output.push('\n');
        }
        for &index in &selected {
            writeln!(output, "{:<width$} : {}", names[index], values[index])
                .expect("writing to a string cannot fail");
        }
    }
    Ok(output)
}

fn run(cli: Cli) -> Result<(), String> {
    let bytes = match cli.input.as_deref() {
        Some(path) if path != std::path::Path::new("-") => std::fs::read(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?,
        _ => {
            let mut bytes = Vec::new();
            io::stdin()
                .lock()
                .read_to_end(&mut bytes)
                .map_err(|error| format!("cannot read standard input: {error}"))?;
            bytes
        }
    };
    let input = String::from_utf8(bytes)
        .map_err(|error| format!("input is not valid UTF-8: {}", error.utf8_error()))?;
    let output = format_records(&input, &cli.fields)?;
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(output.as_bytes())
        .and_then(|()| stdout.flush())
        .map_err(|error| format!("cannot write standard output: {error}"))
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("formatlist: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::format_records;

    #[test]
    fn aligns_properties_and_separates_records() {
        let input = "Name\tStatus\nAlice\tReady\nBob\tWaiting\n";
        assert_eq!(
            format_records(input, &[]).unwrap(),
            "Name   : Alice\nStatus : Ready\n\nName   : Bob\nStatus : Waiting\n"
        );
    }

    #[test]
    fn selects_properties_in_requested_order_and_preserves_empty_values() {
        let fields = vec!["Status".to_owned(), "Name".to_owned()];
        assert_eq!(
            format_records("Name\tIgnored\tStatus\r\nAlice\tx\t\r\n", &fields).unwrap(),
            "Status : \nName   : Alice\n"
        );
    }

    #[test]
    fn rejects_empty_and_duplicate_property_names() {
        assert_eq!(
            format_records("Name\tName\nAlice\tReady\n", &[]).unwrap_err(),
            "line 1: duplicate property name \"Name\""
        );
        assert_eq!(
            format_records("Name\t\nAlice\tReady\n", &[]).unwrap_err(),
            "line 1: property name 2 is empty"
        );
    }

    #[test]
    fn rejects_inconsistent_rows_including_unselected_fields() {
        let fields = vec!["Name".to_owned()];
        assert_eq!(
            format_records("Name\tStatus\nAlice\tReady\nBob\n", &fields).unwrap_err(),
            "line 3: expected 2 fields, found 1"
        );
        assert!(format_records("Name\nAlice\textra\n", &[]).is_err());
    }

    #[test]
    fn rejects_unknown_fields_even_without_records() {
        let fields = vec!["Missing".to_owned()];
        assert_eq!(
            format_records("Name\n", &fields).unwrap_err(),
            "unknown selected field \"Missing\""
        );
    }

    #[test]
    fn handles_empty_input_header_only_and_empty_single_field_records() {
        assert!(format_records("", &[]).is_err());
        assert_eq!(format_records("Name\n", &[]).unwrap(), "");
        assert_eq!(format_records("Name\n\n", &[]).unwrap(), "Name : \n");
    }

    #[test]
    fn supports_utf8_names_and_a_byte_order_mark() {
        assert_eq!(
            format_records("\u{feff}État\tNom\nPrêt\tZoë\n", &[]).unwrap(),
            "État : Prêt\nNom  : Zoë\n"
        );
    }
}
