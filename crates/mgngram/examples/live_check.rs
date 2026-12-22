// Live MTProto proof: create an auth key on DC2, invoke help.getConfig
// through initConnection/invokeWithLayer, and ping. No account needed.

use mgngram::session::Session;
use mgngram::tl::generated::functions::{InitConnection, InvokeWithLayer, help::GetConfig};
use mgngram::tl::generated::types::Config;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let (session, _updates) = Session::connect(("149.154.167.51", 443), 2, None)
        .await
        .expect("auth key creation + connect");
    println!("auth key created, session connected to DC2");

    let config = session
        .invoke(&InvokeWithLayer {
            layer: 237,
            query: InitConnection {
                api_id: 0,
                device_model: "MGNGRAM".to_owned(),
                system_version: "Rust".to_owned(),
                app_version: "0.1.0".to_owned(),
                system_lang_code: "en".to_owned(),
                lang_pack: String::new(),
                lang_code: "en".to_owned(),
                proxy: None,
                params: None,
                query: GetConfig {},
            },
        })
        .await
        .expect("help.getConfig");
    let Config::Config {
        this_dc,
        dc_options,
        ..
    } = config;
    println!(
        "help.getConfig ok: this_dc={this_dc}, dc_options={}",
        dc_options.len()
    );

    session.ping().await.expect("ping");
    println!("ping/pong ok");
}
