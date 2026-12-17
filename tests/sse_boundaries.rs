use llmserde::SseFrameParser;

#[test]
fn every_split_preserves_all_sse_line_endings() {
    for separator in ["\n", "\r\n", "\r"] {
        let input = format!("data: x{separator}{separator}");
        for split in 0..=input.len() {
            let mut parser = SseFrameParser::new();
            let mut lines = Vec::new();
            for part in [&input[..split], &input[split..]] {
                parser.push(part).unwrap();
                parser.drain_lines(|line| lines.push(line.to_owned()));
            }
            parser.end_of_stream();
            parser.drain_lines(|line| lines.push(line.to_owned()));
            assert_eq!(
                lines,
                ["data: x", ""],
                "separator {separator:?}, split {split}"
            );
        }
    }
}

#[test]
fn incremental_line_api_preserves_all_sse_line_endings() {
    for separator in ["\n", "\r\n", "\r"] {
        let input = format!("data: x{separator}{separator}");
        for split in 0..=input.len() {
            let mut parser = SseFrameParser::new();
            let mut lines = Vec::new();
            for part in [&input[..split], &input[split..]] {
                parser.push(part).unwrap();
                while let Some(line) = parser.next_line() {
                    lines.push(line.to_owned());
                }
            }
            parser.end_of_stream();
            while let Some(line) = parser.next_line() {
                lines.push(line.to_owned());
            }
            assert_eq!(
                lines,
                ["data: x", ""],
                "separator {separator:?}, split {split}"
            );
        }
    }
}
