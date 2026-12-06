use quota_pulse::tray::{render_icon_with_text_color, tray_color};
use std::{fs, io::Write};

fn main() -> std::io::Result<()> {
    fs::create_dir_all("target")?;
    preview("target/icon-preview.ppm", [25, 30, 38])?;
    preview("target/weekly-icon-preview.ppm", [29, 78, 216])
}

fn preview(path: &str, text_color: [u8; 3]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    let texts = ["0%", "4%", "5%", "30%", "70%", "100%", "?", "..."];
    let sizes = [16, 22, 24, 32, 48, 64];
    let backgrounds = [[245, 245, 248], [30, 30, 35]];
    let cell = 80;
    let width = texts.len() * cell;
    writeln!(
        file,
        "P6\n{width} {}\n255",
        sizes.len() * backgrounds.len() * cell
    )?;
    for background in backgrounds {
        for size in sizes {
            let icons: Vec<_> = texts
                .iter()
                .map(|text| {
                    let color = text
                        .trim_end_matches('%')
                        .parse::<f64>()
                        .map(tray_color)
                        .unwrap_or([255, 160, 180, 205]);
                    render_icon_with_text_color(text, color, text_color, size)
                })
                .collect();
            let margin = (cell - size as usize) / 2;
            for y in 0..cell {
                for x in 0..width {
                    let local_x = x % cell;
                    let mut rgb = background;
                    if (margin..margin + size as usize).contains(&local_x)
                        && (margin..margin + size as usize).contains(&y)
                    {
                        let i = ((y - margin) * size as usize + local_x - margin) * 4;
                        let pixel = &icons[x / cell].data[i..i + 4];
                        for channel in 0..3 {
                            rgb[channel] = ((u32::from(pixel[channel + 1]) * u32::from(pixel[0])
                                + u32::from(background[channel]) * (255 - u32::from(pixel[0]))
                                + 127)
                                / 255) as u8;
                        }
                    }
                    file.write_all(&rgb)?;
                }
            }
        }
    }
    Ok(())
}
