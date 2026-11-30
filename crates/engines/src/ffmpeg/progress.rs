/// The share of `duration` seconds done, read from one line of ffmpeg's `-progress` output.
pub fn fraction(line: &str, duration: Option<f64>) -> Option<f32> {
    let (key, value) = line.split_once('=')?;
    match key {
        "progress" if value == "end" => Some(1.0),
        "out_time_us" => {
            let duration = duration.filter(|seconds| *seconds > 0.0)?;
            let micros: i64 = value.trim().parse().ok()?;
            let done = micros.max(0) as f64 / 1_000_000.0;
            Some((done / duration).min(1.0) as f32)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::fraction;

    #[test]
    fn out_time_becomes_a_share_of_the_duration() {
        assert_eq!(fraction("out_time_us=2500000", Some(10.0)), Some(0.25));
        assert_eq!(fraction("out_time_us=12000000", Some(10.0)), Some(1.0));
        assert_eq!(fraction("out_time_us=-40000", Some(10.0)), Some(0.0));
    }

    #[test]
    fn end_is_done_even_without_a_duration() {
        assert_eq!(fraction("progress=end", None), Some(1.0));
        assert_eq!(fraction("progress=continue", Some(10.0)), None);
    }

    #[test]
    fn other_lines_and_unknown_values_are_ignored() {
        assert_eq!(fraction("out_time_us=N/A", Some(10.0)), None);
        assert_eq!(fraction("out_time_us=1000000", None), None);
        assert_eq!(fraction("out_time_us=1000000", Some(0.0)), None);
        assert_eq!(fraction("out_time=00:00:01.000000", Some(10.0)), None);
        assert_eq!(fraction("frame=24", Some(10.0)), None);
        assert_eq!(fraction("", Some(10.0)), None);
    }
}
