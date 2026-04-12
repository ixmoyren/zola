use errors::{bail, Result};
use swc_common::{sync::Lrc, FileName, FilePathMapping, SourceMap, GLOBALS};
use swc_html_codegen::writer::basic::BasicHtmlWriter;
use swc_html_codegen::{CodeGenerator, CodegenConfig, Emit};
use swc_html_parser::parse_file_as_document;
use swc_html_parser::parser::ParserConfig;

pub fn html(html: String) -> Result<String> {
    GLOBALS.set(&Default::default(), || minify_html(html))
}

fn minify_html(input: String) -> Result<String> {
    let source_map = Lrc::new(SourceMap::new(FilePathMapping::empty()));
    let source_file = source_map.new_source_file(FileName::Anon.into(), input);

    let parser_config = ParserConfig::default();

    let mut errors = Vec::new();
    let mut document = match parse_file_as_document(&source_file, parser_config, &mut errors) {
        Ok(doc) => doc,
        Err(err) => bail!("Failed to parse html: {:?}", err),
    };

    let minifier_options = swc_html_minifier::option::MinifyOptions::default();

    swc_html_minifier::minify_document(&mut document, &minifier_options);

    let mut buf = String::new();
    let wr = BasicHtmlWriter::new(&mut buf, None, Default::default());
    let mut generator = CodeGenerator::new(
        wr,
        CodegenConfig { minify: true, keep_head_and_body: Some(true), ..Default::default() },
    );

    if let Err(err) = generator.emit(&document) {
        bail!("Failed to emit html: {:?}", err);
    }

    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    // https://github.com/getzola/zola/issues/1292
    #[test]
    fn can_minify_html() {
        let input = r#"
<!doctype html>
<html>
<head>
  <meta charset="utf-8">
</head>
<body>


    <p>Example blog post</p>

  FOO BAR
</body>
</html>
"#;
        let expected = r#"<!doctype html><head><meta charset=utf-8></head><body><p>Example blog post</p>

  FOO BAR</body>"#;
        let res = html(input.to_owned()).unwrap();
        assert_eq!(res, expected);
    }

    // https://github.com/getzola/zola/issues/1304
    #[test]
    fn can_minify_multibyte_characters() {
        let input = r#"
俺が好きなのはキツネの…ケツねｗ
ー丁寧なインタネット生活の人より
"#;
        let expected = r#"<head></head><body>俺が好きなのはキツネの…ケツねｗ
ー丁寧なインタネット生活の人より</body>"#;
        let res = html(input.to_owned()).unwrap();
        assert_eq!(res, expected);
    }

    // https://github.com/getzola/zola/issues/1300
    #[test]
    fn can_minify_and_preserve_whitespace_in_pre_elements() {
        let input = r#"
<!doctype html>
<html>
<head>
  <meta charset="utf-8">
</head>
<body>
  <pre><code>fn main() {
    println!("Hello, world!");
    <span>loop {
      println!("Hello, world!");
    }</span>
  }
  </code></pre>
</body>
</html>
"#;
        let expected = r#"<!doctype html><head><meta charset=utf-8></head><body><pre><code>fn main() {
    println!("Hello, world!");
    <span>loop {
      println!("Hello, world!");
    }</span>
  }
  </code></pre></body>"#;
        let res = html(input.to_owned()).unwrap();
        assert_eq!(res, expected);
    }

    // https://github.com/getzola/zola/issues/1765
    #[test]
    fn can_minify_css() {
        let input = r#"
<!doctype html>
<html>
<head>
  <meta charset="utf-8">
  <style>
    p {
      color: white;
      margin-left: 10000px;
    }
  </style>
</head>
<body>


    <p>Example blog post</p>

  FOO BAR
</body>
</html>
"#;
        let expected = r#"<!doctype html><head><meta charset=utf-8><style>p{color:white;margin-left:1e4px}</style></head><body><p>Example blog post</p>

  FOO BAR</body>"#;
        let res = html(input.to_owned()).unwrap();
        assert_eq!(res, expected);
    }

    // https://github.com/getzola/zola/issues/1765
    // https://github.com/getzola/zola/issues/2731
    #[ignore]
    #[test]
    fn can_minify_js() {
        let input = r#"
<!doctype html>
<html>
<head>
  <meta charset="utf-8">
  <script>
    alert("Hello World!");
    console.log("Some information: %o", information);
  </script>
</head>
<body>


    <p>Example blog post</p>

  FOO BAR
</body>
</html>
"#;
        let expected = r#"<!doctype html><head><meta charset=utf-8><script>alert("Hello World!"),console.log("Some information: %o",information)</script></head><body><p>Example blog post</p>

  FOO BAR</body>"#;
        let res = html(input.to_owned()).unwrap();
        assert_eq!(res, expected);
    }
}
