//! `aftercast-tui`: the command line with the terminal app in it. `aftercast` hands over to it
//! when it is there.

fn main() -> std::process::ExitCode {
    aftercast::cli_main(Some(ac_tui::SCREEN))
}
