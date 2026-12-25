//! Prints the OpenAPI document. `./verify api --bless` saves it as `api/openapi.json`.

#[allow(clippy::print_stdout)]
fn main() {
    println!("{}", sl_api::openapi_json());
}
