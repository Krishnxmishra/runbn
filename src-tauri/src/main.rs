#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Coding apps start `runbn mcp` to reach the local models. See mcp.rs.
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        return runbn_lib::connect();
    }
    runbn_lib::run()
}
