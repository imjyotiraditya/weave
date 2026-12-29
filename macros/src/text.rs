//! Text with values in braces, such as `"{count} km"`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::{Error, Expr, LitStr, Result};

/// A closure that formats `text`, the text if it only has escaped braces, or `None` if it has no braces.
///
/// The closure keeps clones of the values it only names, so a text does not
/// take them away from the views around it.
pub fn expand(text: &LitStr) -> Result<Option<TokenStream>> {
    let source = text.value();
    if !source.contains(['{', '}']) {
        return Ok(None);
    }
    let span = text.span();
    let mut format = String::new();
    let mut names = Vec::new();
    let mut named = Vec::new();
    let mut values = Vec::new();
    let mut rest = source.as_str();
    while let Some(at) = rest.find(['{', '}']) {
        format.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some(escaped) = ["{{", "}}"].into_iter().find(|e| rest.starts_with(e)) {
            format.push_str(escaped);
            rest = &rest[2..];
            continue;
        }
        let Some(end) = closing_brace(rest) else {
            let message = "a brace without its other half; write it twice to show one";
            return Err(Error::new(span, message));
        };
        let (value, style) = split_style(&rest[1..end]);
        rest = &rest[end + 1..];
        if value.trim().is_empty() {
            return Err(Error::new(span, "a value is missing between the braces"));
        }
        let value: Expr = LitStr::new(value, span).parse()?;
        if matches!(&value, Expr::Path(path) if path.path.get_ident().is_some()) {
            let name = format_ident!(
                "value{}",
                names.len(),
                span = proc_macro2::Span::mixed_site()
            );
            values.push(quote_spanned!(span=> #name));
            names.push(name);
            named.push(value);
        } else {
            values.push(quote_spanned!(span=> #value));
        }
        format.push('{');
        format.push_str(style);
        format.push('}');
    }
    format.push_str(rest);
    if values.is_empty() {
        let plain = LitStr::new(&source.replace("{{", "{").replace("}}", "}"), span);
        return Ok(Some(quote!(#plain)));
    }
    let format = LitStr::new(&format, span);
    Ok(Some(quote_spanned! {span=> {
        #(
            #[allow(clippy::clone_on_copy)]
            let #names = ::core::clone::Clone::clone(&#named);
        )*
        #[allow(clippy::useless_format)]
        let text = move || ::std::format!(#format, #(#values),*);
        text
    }}))
}

/// Where the brace that `text` starts with is closed.
fn closing_brace(text: &str) -> Option<usize> {
    let mut depth = 0;
    text.char_indices().find_map(|(i, c)| {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        (depth == 0).then_some(i)
    })
}

/// Splits `value:style` at the first colon that is not part of a path or
/// inside brackets. The style keeps its colon.
fn split_style(text: &str) -> (&str, &str) {
    let mut depth = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ':' if chars.next_if(|next| next.1 == ':').is_none() && depth == 0 => {
                return text.split_at(i);
            }
            _ => {}
        }
    }
    (text, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_style_follows_a_single_colon() {
        assert_eq!(split_style("count"), ("count", ""));
        assert_eq!(split_style("level * 100.0:.1"), ("level * 100.0", ":.1"));
        assert_eq!(split_style("f32::MAX:>5"), ("f32::MAX", ":>5"));
        assert_eq!(split_style("Point { x: 1 }.x"), ("Point { x: 1 }.x", ""));
    }

    #[test]
    fn braces_come_in_pairs() {
        let expand = |text| expand(&LitStr::new(text, proc_macro2::Span::call_site()));
        assert!(expand("plain").is_ok_and(|text| text.is_none()));
        assert!(expand("{{plain}}").is_ok_and(|text| text.is_some()));
        assert!(expand("{a} of {b.get()}").is_ok_and(|text| text.is_some()));
        for wrong in ["{", "}", "{}", "{a", "{a b}"] {
            assert!(expand(wrong).is_err(), "{wrong}");
        }
    }
}
