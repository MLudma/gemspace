use resend_rs::{
    Error, Resend,
    types::{CreateEmailBaseOptions, CreateEmailResponse},
};
use tokio::runtime::Runtime;

pub struct ResendClient {
    client: Resend,
}

const LINKSHARE_BODY: &str = r#"
Someone wants you to see this!!

> {NOTE}

=> {LINK}
"#;

impl ResendClient {
    pub fn new() -> Self {
        let api = std::env::var("RESEND_API_KEY")
            .expect("RESEND_API_KEY environment variable must be set");

        let client = Resend::new(&api);

        Self { client }
    }

    pub fn send(&self, email: CreateEmailBaseOptions) -> Result<CreateEmailResponse, Error> {
        let Ok(runtime) = Runtime::new() else {
            eprintln!("ResendEmail: [send] could not get tokio runtime");
            return Err(Error::Other("Could not get tokio runtime".to_string()));
        };

        let result = runtime.block_on(self.client.emails.send(email));
        result
    }

    pub fn send_link_share(&self, link: String, note: Option<String>) -> Result<(), ()> {
        let email = CreateEmailBaseOptions::new(
            "gemini@infra.shorky.me",
            ["gemini@contains.love"],
            "Linkshare :3",
        )
        .with_text(
            &LINKSHARE_BODY
                .replace("{LINK}", &link)
                .replace("{NOTE}", &note.unwrap_or("No note :(".to_string())),
        );

        if let Err(e) = self.send(email) {
            eprintln!("Resent: [linkshare] faild to send email\n\n{:?}\n", e);
            Err(())
        } else {
            Ok(())
        }
    }
}
