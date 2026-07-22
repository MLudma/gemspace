use url::Url;

use crate::all_pages;
use crate::response::Response;

pub fn route(url: &Url) -> Response {
    all_pages::route(url)
}
