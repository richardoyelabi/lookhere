//! Read the text in a screenshot, with PaddleOCR's small models run in pure Rust.

use std::path::Path;

use anyhow::{Context, Result};
use image::RgbImage;
use image::imageops::{self, FilterType};
use rten::Model;
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};

use crate::geometry::Rect;
use crate::redact;

/// One run of text. `letters` holds the left edge of each character, plus the right edge of all.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    pub text: String,
    pub rect: Rect,
    pub letters: Vec<f32>,
}

pub trait ReadText {
    /// Finds where text is, without reading it.
    fn find(&self, image: &RgbImage) -> Result<Vec<Rect>>;
    fn read(&self, image: &RgbImage, places: &[Rect]) -> Result<Vec<Option<TextLine>>>;
}

/// A screenshot's text with secrets already hidden, and where to paint over them.
#[derive(Clone, Debug, Default)]
pub struct ScreenText {
    pub lines: Vec<TextLine>,
    pub secrets: Vec<Rect>,
}

/// A screenshot kept so that the next one only has to read what changed.
pub struct Previous {
    image: RgbImage,
    lines: Vec<TextLine>,
}

/// Read a screenshot, keeping the words of lines whose pixels are the same as last time.
pub fn read_screen(
    reader: &dyn ReadText,
    image: RgbImage,
    previous: Option<&Previous>,
) -> Result<(ScreenText, Previous)> {
    let places = reader.find(&image)?;
    let known: Vec<Option<TextLine>> = places
        .iter()
        .map(|place| {
            let previous = previous?;
            let line = previous.lines.iter().find(|line| covers_same(&line.rect, place))?;
            same_pixels(&previous.image, &image, place).then(|| line.clone())
        })
        .collect();
    let unread: Vec<Rect> =
        places.iter().zip(&known).filter(|(_, known)| known.is_none()).map(|(p, _)| *p).collect();
    let mut fresh = reader.read(&image, &unread)?.into_iter();
    let mut lines: Vec<TextLine> =
        known.into_iter().filter_map(|known| known.or_else(|| fresh.next().flatten())).collect();
    in_reading_order(&mut lines);
    Ok((hide_secrets(&lines), Previous { image, lines }))
}

/// Top to bottom, and left to right within a row.
fn in_reading_order(lines: &mut Vec<TextLine>) {
    lines.sort_by(|a, b| a.rect.center().1.total_cmp(&b.rect.center().1));
    let mut rows: Vec<Vec<TextLine>> = Vec::new();
    for line in lines.drain(..) {
        match rows.last_mut() {
            Some(row) if row[0].rect.same_row(&line.rect) => row.push(line),
            _ => rows.push(vec![line]),
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.rect.left.total_cmp(&b.rect.left));
    }
    lines.extend(rows.into_iter().flatten());
}

fn covers_same(a: &Rect, b: &Rect) -> bool {
    let shared = a.overlap(b);
    shared > 0.8 * a.area().max(b.area())
}

fn same_pixels(a: &RgbImage, b: &RgbImage, place: &Rect) -> bool {
    if a.dimensions() != b.dimensions() {
        return false;
    }
    let (left, right) = (place.left.max(0.0) as u32, (place.right as u32).min(a.width()));
    let (top, bottom) = (place.top.max(0.0) as u32, (place.bottom as u32).min(a.height()));
    // A changed letter is judged within its own column, so a long line cannot hide it.
    (left..right).step_by(8).all(|from| {
        let mut difference = 0u32;
        let mut count = 0u32;
        for y in top..bottom {
            for x in from..(from + 8).min(right) {
                difference += u32::from(a.get_pixel(x, y)[1].abs_diff(b.get_pixel(x, y)[1]));
                count += 1;
            }
        }
        difference < 4 * count.max(1)
    })
}

/// Secrets are looked for along whole rows, because a card number is often read in pieces.
fn hide_secrets(lines: &[TextLine]) -> ScreenText {
    let mut hidden = ScreenText::default();
    let mut rows: Vec<Vec<&TextLine>> = Vec::new();
    for line in lines {
        match rows.last_mut() {
            Some(row) if follows(row.last().expect("rows are never empty"), line) => row.push(line),
            _ => rows.push(vec![line]),
        }
    }
    for row in rows {
        let joined = row.iter().map(|line| line.text.as_str()).collect::<Vec<_>>().join(" ");
        let secrets = redact::find(&joined);
        let mut start = 0;
        for line in row {
            let end = start + line.text.len();
            let mut text = String::new();
            let mut from = start;
            for secret in secrets.iter().filter(|s| s.range.start < end && s.range.end > start) {
                let (first, last) = (secret.range.start.max(start), secret.range.end.min(end));
                text.push_str(&joined[from..first]);
                if secret.range.start >= start {
                    text.push_str(&format!("[{} hidden]", secret.label));
                }
                from = last;
                hidden.secrets.push(letters_rect(line, first - start, last - start));
            }
            text.push_str(&joined[from..end]);
            start = end + 1;
            if !text.trim().is_empty() {
                hidden.lines.push(TextLine { text, ..line.clone() });
            }
        }
    }
    hidden
}

fn follows(before: &TextLine, after: &TextLine) -> bool {
    before.rect.same_row(&after.rect)
        && after.rect.left - before.rect.right < 2.0 * after.rect.height()
}

fn letters_rect(line: &TextLine, first: usize, last: usize) -> Rect {
    let count = |bytes: usize| line.text[..bytes].chars().count().min(line.letters.len() - 1);
    let margin = 0.3 * line.rect.height();
    Rect {
        left: line.letters[count(first)] - margin,
        right: line.letters[count(last)] + margin,
        ..line.rect
    }
}

pub struct PaddleText {
    finder: Model,
    reader: Model,
    alphabet: Vec<String>,
}

const LINE_HEIGHT: u32 = 48;
const BATCH: usize = 8;
/// The finder's longest side. A 4K screen is halved for finding and read at full size.
const FIND_EDGE: f32 = 1920.0;

impl PaddleText {
    pub fn load(finder: &Path, reader: &Path) -> Result<Self> {
        let open = |path: &Path| {
            Model::load_file(path).with_context(|| format!("could not load {}", path.display()))
        };
        let (finder, reader) = (open(finder)?, open(reader)?);
        let characters = reader
            .metadata()
            .fields()
            .find(|(name, _)| *name == "character")
            .context("the text model does not list its characters")?
            .1
            .to_string();
        // Class 0 means "no letter here"; a space follows the listed characters.
        let alphabet = std::iter::once("")
            .chain(characters.lines())
            .chain(std::iter::once(" "))
            .map(str::to_string)
            .collect();
        Ok(Self { finder, reader, alphabet })
    }

    fn read_batch(&self, crops: &[RgbImage]) -> Result<Vec<(String, f32, Vec<f32>)>> {
        let width = crops.iter().map(|crop| crop.width()).max().unwrap_or(1);
        let mut input =
            NdTensor::<f32, 4>::zeros([crops.len(), 3, LINE_HEIGHT as usize, width as usize]);
        for (index, crop) in crops.iter().enumerate() {
            fill(&mut input, index, crop);
        }
        let output = self.run(&self.reader, &input)?;
        let (steps, classes) = (output.shape()[1], output.shape()[2]);
        let scores = output.to_vec();
        let step_width = width as f32 / steps as f32;
        Ok(scores
            .chunks(steps * classes)
            .map(|line| self.decode(line, classes, step_width))
            .collect())
    }

    /// Keep the best letter at each step, dropping blanks and repeats.
    fn decode(&self, scores: &[f32], classes: usize, step_width: f32) -> (String, f32, Vec<f32>) {
        let (mut text, mut letters, mut sure) = (String::new(), Vec::new(), Vec::new());
        let mut last = 0;
        for (step, scores) in scores.chunks(classes).enumerate() {
            let (class, score) = scores
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .expect("the model has classes");
            if class != last && class != 0 {
                let letter = self.alphabet.get(class).map_or("", String::as_str);
                text.push_str(letter);
                letters.extend(letter.chars().map(|_| step as f32 * step_width));
                sure.push(*score);
            }
            last = class;
        }
        let confidence = sure.iter().sum::<f32>() / sure.len().max(1) as f32;
        (text, confidence, letters)
    }

    fn run(&self, model: &Model, input: &NdTensor<f32, 4>) -> Result<Tensor<f32>> {
        Ok(model.run_one(input.view().into(), None)?.try_into()?)
    }
}

/// PaddleOCR expects blue, green, red, scaled to -1..1.
fn fill(input: &mut NdTensor<f32, 4>, index: usize, image: &RgbImage) {
    for (x, y, pixel) in image.enumerate_pixels() {
        for channel in 0..3 {
            input[[index, channel, y as usize, x as usize]] =
                f32::from(pixel[2 - channel]) / 127.5 - 1.0;
        }
    }
}

impl ReadText for PaddleText {
    fn find(&self, image: &RgbImage) -> Result<Vec<Rect>> {
        let shrink = (FIND_EDGE / image.width().max(image.height()) as f32).min(1.0);
        let fit = |side: u32| (((side as f32 * shrink) / 32.0).round() as u32).max(1) * 32;
        let (width, height) = (fit(image.width()), fit(image.height()));
        let small = imageops::resize(image, width, height, FilterType::Triangle);
        let mut input = NdTensor::<f32, 4>::zeros([1, 3, height as usize, width as usize]);
        fill(&mut input, 0, &small);
        let likely = self.run(&self.finder, &input)?.to_vec();
        let (sx, sy) = (image.width() as f32 / width as f32, image.height() as f32 / height as f32);
        Ok(text_boxes(&likely, width as usize)
            .into_iter()
            .map(|b| {
                Rect::new(
                    (b.left * sx).max(0.0),
                    (b.top * sy).max(0.0),
                    (b.right * sx).min(image.width() as f32),
                    (b.bottom * sy).min(image.height() as f32),
                )
            })
            .collect())
    }

    fn read(&self, image: &RgbImage, places: &[Rect]) -> Result<Vec<Option<TextLine>>> {
        let crops: Vec<RgbImage> = places
            .iter()
            .map(|place| {
                let (width, height) =
                    (place.width().max(1.0) as u32, place.height().max(1.0) as u32);
                let crop =
                    imageops::crop_imm(image, place.left as u32, place.top as u32, width, height);
                let new_width = (width * LINE_HEIGHT).div_ceil(height).clamp(16, 3200);
                imageops::resize(&*crop, new_width, LINE_HEIGHT, FilterType::Triangle)
            })
            .collect();
        // Reading lines of similar length together avoids padding short ones.
        let mut order: Vec<usize> = (0..places.len()).collect();
        order.sort_by_key(|index| crops[*index].width());
        let mut lines = vec![None; places.len()];
        for batch in order.chunks(BATCH) {
            let images: Vec<RgbImage> = batch.iter().map(|index| crops[*index].clone()).collect();
            for (index, (text, confidence, letters)) in batch.iter().zip(self.read_batch(&images)?)
            {
                if confidence < 0.6 || text.trim().is_empty() {
                    continue;
                }
                let rect = places[*index];
                let scale = rect.width() / crops[*index].width() as f32;
                let mut letters: Vec<f32> = letters.iter().map(|x| rect.left + x * scale).collect();
                letters.push(rect.right);
                lines[*index] = Some(TextLine { text, rect, letters });
            }
        }
        Ok(lines)
    }
}

/// Turn the finder's map of likely text into boxes. The map marks only the middle of each line,
/// so boxes are grown back by an amount that depends on their shape.
fn text_boxes(likely: &[f32], width: usize) -> Vec<Rect> {
    const LIKELY: f32 = 0.2;
    const SURE: f32 = 0.45;
    const GROW: f32 = 1.4;
    let height = likely.len() / width;
    let mut open: Vec<bool> = likely.iter().map(|value| *value > LIKELY).collect();
    let mut boxes = Vec::new();
    for start in 0..open.len() {
        if !std::mem::take(&mut open[start]) {
            continue;
        }
        let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
        let (mut total, mut count) = (0.0, 0.0);
        let mut queue = vec![start];
        while let Some(at) = queue.pop() {
            let (x, y) = (at % width, at / width);
            (left, top) = (left.min(x), top.min(y));
            (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
            total += likely[at];
            count += 1.0;
            let neighbors = [
                (x > 0).then(|| at - 1),
                (x + 1 < width).then(|| at + 1),
                (y > 0).then(|| at - width),
                (y + 1 < height).then(|| at + width),
            ];
            for next in neighbors.into_iter().flatten() {
                if std::mem::take(&mut open[next]) {
                    queue.push(next);
                }
            }
        }
        let found = Rect::new(left as f32, top as f32, right as f32, bottom as f32);
        if total / count < SURE || found.width().min(found.height()) < 3.0 {
            continue;
        }
        let by = found.area() * GROW / (2.0 * (found.width() + found.height()));
        boxes.push(found.grow(by));
    }
    boxes
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    pub fn line(text: &str, left: f32, top: f32) -> TextLine {
        let count = text.chars().count();
        let letters = (0..=count).map(|index| left + index as f32 * 10.0).collect();
        TextLine {
            text: text.into(),
            rect: Rect::new(left, top, left + count as f32 * 10.0, top + 20.0),
            letters,
        }
    }

    #[test]
    fn a_card_number_read_in_pieces_is_hidden_and_covered() {
        let lines = [
            line("Card", 0.0, 0.0),
            line("4242 4242", 60.0, 0.0),
            line("4242 4242", 160.0, 0.0),
            line("Paid", 0.0, 40.0),
        ];
        let hidden = hide_secrets(&lines);
        let texts: Vec<_> = hidden.lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["Card", "[card number hidden]", "Paid"]);
        assert_eq!(hidden.secrets.len(), 2);
        assert!(hidden.secrets[0].left < 60.0 && hidden.secrets[1].right > 250.0);
    }

    #[test]
    fn only_the_secret_part_of_a_line_is_covered() {
        let hidden = hide_secrets(&[line("password: hunter2222", 0.0, 0.0)]);
        assert_eq!(hidden.lines[0].text, "password: [password hidden]");
        assert_eq!(hidden.secrets, [Rect::new(94.0, 0.0, 206.0, 20.0)]);
    }

    #[test]
    fn lines_on_staggered_rows_are_put_in_reading_order() {
        let mut lines: Vec<TextLine> = (0..60)
            .map(|i| line(&i.to_string(), (i * 37 % 60) as f32 * 30.0, i as f32 * 7.0))
            .collect();
        lines.reverse();
        in_reading_order(&mut lines);
        assert_eq!(lines.len(), 60);
        let mut row = [line("b", 90.0, 3.0), line("c", 0.0, 40.0), line("a", 0.0, 6.0)].to_vec();
        in_reading_order(&mut row);
        assert_eq!(row.iter().map(|l| l.text.as_str()).collect::<String>(), "abc");
    }

    #[test]
    fn boxes_grow_back_to_the_size_of_the_text() {
        let mut likely = vec![0.0; 100 * 40];
        for y in 10..16 {
            likely[y * 100 + 20..y * 100 + 70].fill(0.9);
        }
        let boxes = text_boxes(&likely, 100);
        assert_eq!(boxes.len(), 1);
        assert!(boxes[0].top < 8.0 && boxes[0].bottom > 18.0 && boxes[0].left > 10.0);
    }

    struct Counting(RefCell<Vec<usize>>);

    impl ReadText for Counting {
        fn find(&self, _: &RgbImage) -> Result<Vec<Rect>> {
            Ok(vec![Rect::new(0.0, 0.0, 40.0, 20.0), Rect::new(0.0, 40.0, 40.0, 60.0)])
        }

        fn read(&self, _: &RgbImage, places: &[Rect]) -> Result<Vec<Option<TextLine>>> {
            self.0.borrow_mut().push(places.len());
            Ok(places.iter().map(|p| Some(line("word", p.left, p.top))).collect())
        }
    }

    #[test]
    fn only_changed_lines_are_read_again() {
        let reader = Counting(RefCell::default());
        let first = RgbImage::new(100, 80);
        let mut second = first.clone();
        second.put_pixel(10, 50, image::Rgb([255; 3]));
        for x in 8..16 {
            second.put_pixel(x, 45, image::Rgb([255; 3]));
        }
        let (_, previous) = read_screen(&reader, first, None).unwrap();
        let (text, _) = read_screen(&reader, second, Some(&previous)).unwrap();
        assert_eq!(*reader.0.borrow(), [2, 1]);
        assert_eq!(text.lines.len(), 2);
    }
}
