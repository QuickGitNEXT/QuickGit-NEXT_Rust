use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeIcon {
    Plus,
    Home,
    Menu,
    Close,
    /// Material-style ArrowBack (matches Kotlin Icons.Default.ArrowBack).
    Back,
    Refresh,
    Status,
    Branches,
    History,
    Remotes,
    Files,
    Issues,
    Pulls,
    Actions,
    Releases,
    Wiki,
    Settings,
    // Task / action glyphs used on phone toolbars and cards.
    Fetch,
    Checkout,
    Play,
    Commit,
    Push,
    Pull,
    Paste,
    Search,
    Folder,
    Download,
    Upload,
    Check,
    Trash,
    Edit,
    Copy,
    Cloud,
}

fn paint_polyline(painter: &egui::Painter, points: Vec<egui::Pos2>, stroke: egui::Stroke) {
    painter.add(egui::Shape::line(points, stroke));
}

fn paint_closed_line(painter: &egui::Painter, points: Vec<egui::Pos2>, stroke: egui::Stroke) {
    painter.add(egui::Shape::closed_line(points, stroke));
}

fn paint_convex_polygon(painter: &egui::Painter, points: Vec<egui::Pos2>, fill: egui::Color32) {
    painter.add(egui::Shape::convex_polygon(
        points,
        fill,
        egui::Stroke::NONE,
    ));
}

pub fn paint_chrome_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: ChromeIcon,
    color: egui::Color32,
) {
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.5_f32).max(1.0_f32);
    let stroke_w = (r * 0.22_f32).clamp(1.25_f32, 2.25_f32);
    let stroke = egui::Stroke::new(stroke_w, color);

    match icon {
        ChromeIcon::Plus => {
            let d = r * 0.62_f32;
            painter.line_segment([egui::pos2(c.x - d, c.y), egui::pos2(c.x + d, c.y)], stroke);
            painter.line_segment([egui::pos2(c.x, c.y - d), egui::pos2(c.x, c.y + d)], stroke);
        }
        ChromeIcon::Home => {
            let roof_peak = egui::pos2(c.x, c.y - r * 0.72_f32);
            let roof_l = egui::pos2(c.x - r * 0.76_f32, c.y - r * 0.04_f32);
            let roof_r = egui::pos2(c.x + r * 0.76_f32, c.y - r * 0.04_f32);
            paint_polyline(painter, vec![roof_l, roof_peak, roof_r], stroke);

            let base = egui::Rect::from_min_max(
                egui::pos2(c.x - r * 0.52_f32, c.y - r * 0.04_f32),
                egui::pos2(c.x + r * 0.52_f32, c.y + r * 0.68_f32),
            );
            painter.rect_stroke(base, egui::Rounding::same(1.0_f32), stroke);
        }
        ChromeIcon::Menu => {
            let d = r * 0.68_f32;
            for offset in [-0.46_f32, 0.0_f32, 0.46_f32] {
                let y = c.y + r * offset;
                painter.line_segment([egui::pos2(c.x - d, y), egui::pos2(c.x + d, y)], stroke);
            }
        }
        ChromeIcon::Close => {
            let d = r * 0.52_f32;
            painter.line_segment(
                [egui::pos2(c.x - d, c.y - d), egui::pos2(c.x + d, c.y + d)],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(c.x + d, c.y - d), egui::pos2(c.x - d, c.y + d)],
                stroke,
            );
        }
        // Material ArrowBack: shaft + V-shaped head pointing left.
        ChromeIcon::Back => {
            let left = c.x - r * 0.55_f32;
            let right = c.x + r * 0.55_f32;
            let head = r * 0.42_f32;
            // Horizontal shaft
            painter.line_segment([egui::pos2(left, c.y), egui::pos2(right, c.y)], stroke);
            // Arrow head
            paint_polyline(
                painter,
                vec![
                    egui::pos2(left + head, c.y - head),
                    egui::pos2(left, c.y),
                    egui::pos2(left + head, c.y + head),
                ],
                stroke,
            );
        }
        ChromeIcon::Refresh => {
            let radius = r * 0.58_f32;
            let segments = 18;
            let mut pts = Vec::with_capacity(segments + 1);
            for i in 0..=segments {
                let t = i as f32 / segments as f32;
                let angle = -std::f32::consts::FRAC_PI_4 + t * std::f32::consts::TAU * 0.78_f32;
                pts.push(egui::pos2(
                    c.x + radius * angle.cos(),
                    c.y + radius * angle.sin(),
                ));
            }
            paint_polyline(painter, pts, stroke);
            let tip = egui::pos2(
                c.x + radius * (-std::f32::consts::FRAC_PI_4).cos(),
                c.y + radius * (-std::f32::consts::FRAC_PI_4).sin(),
            );
            let arrow = vec![
                tip,
                egui::pos2(tip.x - r * 0.34_f32, tip.y - r * 0.04_f32),
                egui::pos2(tip.x + r * 0.04_f32, tip.y + r * 0.34_f32),
            ];
            paint_convex_polygon(painter, arrow, color);
        }
        ChromeIcon::Branches => {
            let stem_x = c.x - r * 0.36_f32;
            let branch_x = c.x + r * 0.38_f32;
            painter.line_segment(
                [
                    egui::pos2(stem_x, c.y - r * 0.56_f32),
                    egui::pos2(stem_x, c.y + r * 0.56_f32),
                ],
                stroke,
            );
            paint_polyline(
                painter,
                vec![
                    egui::pos2(branch_x, c.y - r * 0.42_f32),
                    egui::pos2(branch_x, c.y - r * 0.06_f32),
                    egui::pos2(stem_x, c.y + r * 0.14_f32),
                ],
                stroke,
            );
            painter.circle_filled(
                egui::pos2(stem_x, c.y - r * 0.56_f32),
                stroke_w * 0.8_f32,
                color,
            );
            painter.circle_filled(
                egui::pos2(stem_x, c.y + r * 0.56_f32),
                stroke_w * 0.8_f32,
                color,
            );
            painter.circle_filled(
                egui::pos2(branch_x, c.y - r * 0.42_f32),
                stroke_w * 0.8_f32,
                color,
            );
        }
        ChromeIcon::History => {
            let radius = r * 0.62_f32;
            painter.circle_stroke(c, radius, stroke);
            painter.line_segment([c, egui::pos2(c.x, c.y - radius * 0.65_f32)], stroke);
            painter.line_segment(
                [
                    c,
                    egui::pos2(c.x + radius * 0.52_f32, c.y + radius * 0.18_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Status => {
            let d = r * 0.55_f32;
            painter.circle_stroke(c, radius_or_min(r * 0.65_f32), stroke);
            paint_polyline(
                painter,
                vec![
                    egui::pos2(c.x - d * 0.55_f32, c.y + d * 0.05_f32),
                    egui::pos2(c.x - d * 0.08_f32, c.y + d * 0.52_f32),
                    egui::pos2(c.x + d * 0.62_f32, c.y - d * 0.42_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Remotes => {
            let box_r = egui::Rect::from_center_size(c, egui::vec2(r * 1.3_f32, r * 1.0_f32));
            painter.rect_stroke(box_r, egui::Rounding::same(2.0_f32), stroke);
            painter.line_segment(
                [
                    egui::pos2(c.x - r * 0.42_f32, c.y),
                    egui::pos2(c.x + r * 0.42_f32, c.y),
                ],
                stroke,
            );
        }
        ChromeIcon::Files => {
            let doc = egui::Rect::from_center_size(c, egui::vec2(r * 1.15_f32, r * 1.42_f32));
            painter.rect_stroke(doc, egui::Rounding::same(1.5_f32), stroke);
            painter.line_segment(
                [
                    egui::pos2(doc.left() + r * 0.25_f32, c.y - r * 0.15_f32),
                    egui::pos2(doc.right() - r * 0.25_f32, c.y - r * 0.15_f32),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(doc.left() + r * 0.25_f32, c.y + r * 0.25_f32),
                    egui::pos2(doc.right() - r * 0.25_f32, c.y + r * 0.25_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Issues => {
            painter.circle_stroke(c, r * 0.65_f32, stroke);
            painter.circle_filled(c, stroke_w * 0.85_f32, color);
        }
        ChromeIcon::Pulls => {
            let l = egui::pos2(c.x - r * 0.42_f32, c.y - r * 0.52_f32);
            let l_bot = egui::pos2(c.x - r * 0.42_f32, c.y + r * 0.52_f32);
            let r_pt = egui::pos2(c.x + r * 0.42_f32, c.y + r * 0.52_f32);
            painter.line_segment([l, l_bot], stroke);
            painter.line_segment(
                [r_pt, egui::pos2(c.x + r * 0.42_f32, c.y - r * 0.15_f32)],
                stroke,
            );
            painter.circle_filled(l, stroke_w * 0.85_f32, color);
            painter.circle_filled(r_pt, stroke_w * 0.85_f32, color);
        }
        ChromeIcon::Actions => {
            let pts = vec![
                egui::pos2(c.x + r * 0.18_f32, c.y - r * 0.72_f32),
                egui::pos2(c.x - r * 0.42_f32, c.y + r * 0.04_f32),
                egui::pos2(c.x + r * 0.04_f32, c.y + r * 0.04_f32),
                egui::pos2(c.x - r * 0.18_f32, c.y + r * 0.72_f32),
                egui::pos2(c.x + r * 0.42_f32, c.y - r * 0.04_f32),
                egui::pos2(c.x - r * 0.04_f32, c.y - r * 0.04_f32),
            ];
            paint_convex_polygon(painter, pts, color);
        }
        ChromeIcon::Releases => {
            let poly = vec![
                egui::pos2(c.x - r * 0.58_f32, c.y - r * 0.58_f32),
                egui::pos2(c.x + r * 0.14_f32, c.y - r * 0.58_f32),
                egui::pos2(c.x + r * 0.66_f32, c.y - r * 0.06_f32),
                egui::pos2(c.x + r * 0.06_f32, c.y + r * 0.66_f32),
                egui::pos2(c.x - r * 0.58_f32, c.y + r * 0.02_f32),
            ];
            paint_closed_line(painter, poly, stroke);
            painter.circle_filled(
                egui::pos2(c.x - r * 0.25_f32, c.y - r * 0.25_f32),
                stroke_w * 0.75_f32,
                color,
            );
        }
        ChromeIcon::Wiki => {
            let book = egui::Rect::from_center_size(c, egui::vec2(r * 1.38_f32, r * 1.15_f32));
            painter.rect_stroke(book, egui::Rounding::same(2.0_f32), stroke);
            painter.line_segment(
                [egui::pos2(c.x, book.top()), egui::pos2(c.x, book.bottom())],
                stroke,
            );
        }
        ChromeIcon::Fetch => {
            // Cloud with down arrow
            let top = c.y - r * 0.15_f32;
            painter.circle_stroke(egui::pos2(c.x - r * 0.28_f32, top), r * 0.32_f32, stroke);
            painter.circle_stroke(
                egui::pos2(c.x + r * 0.22_f32, top + r * 0.05_f32),
                r * 0.28_f32,
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x, c.y - r * 0.05_f32),
                    egui::pos2(c.x, c.y + r * 0.55_f32),
                ],
                stroke,
            );
            paint_polyline(
                painter,
                vec![
                    egui::pos2(c.x - r * 0.28_f32, c.y + r * 0.28_f32),
                    egui::pos2(c.x, c.y + r * 0.55_f32),
                    egui::pos2(c.x + r * 0.28_f32, c.y + r * 0.28_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Checkout => {
            // Arrow into a branch tip
            painter.line_segment(
                [
                    egui::pos2(c.x - r * 0.55_f32, c.y),
                    egui::pos2(c.x + r * 0.25_f32, c.y),
                ],
                stroke,
            );
            paint_polyline(
                painter,
                vec![
                    egui::pos2(c.x + r * 0.05_f32, c.y - r * 0.28_f32),
                    egui::pos2(c.x + r * 0.35_f32, c.y),
                    egui::pos2(c.x + r * 0.05_f32, c.y + r * 0.28_f32),
                ],
                stroke,
            );
            painter.circle_filled(
                egui::pos2(c.x + r * 0.52_f32, c.y),
                stroke_w * 0.9_f32,
                color,
            );
        }
        ChromeIcon::Play => {
            paint_convex_polygon(
                painter,
                vec![
                    egui::pos2(c.x - r * 0.32_f32, c.y - r * 0.52_f32),
                    egui::pos2(c.x + r * 0.55_f32, c.y),
                    egui::pos2(c.x - r * 0.32_f32, c.y + r * 0.52_f32),
                ],
                color,
            );
        }
        ChromeIcon::Commit => {
            painter.circle_stroke(c, r * 0.38_f32, stroke);
            painter.line_segment(
                [
                    egui::pos2(c.x, c.y - r * 0.72_f32),
                    egui::pos2(c.x, c.y - r * 0.38_f32),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x, c.y + r * 0.38_f32),
                    egui::pos2(c.x, c.y + r * 0.72_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Push => {
            painter.line_segment(
                [
                    egui::pos2(c.x, c.y + r * 0.55_f32),
                    egui::pos2(c.x, c.y - r * 0.35_f32),
                ],
                stroke,
            );
            paint_polyline(
                painter,
                vec![
                    egui::pos2(c.x - r * 0.32_f32, c.y - r * 0.05_f32),
                    egui::pos2(c.x, c.y - r * 0.42_f32),
                    egui::pos2(c.x + r * 0.32_f32, c.y - r * 0.05_f32),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - r * 0.45_f32, c.y + r * 0.55_f32),
                    egui::pos2(c.x + r * 0.45_f32, c.y + r * 0.55_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Pull => {
            painter.line_segment(
                [
                    egui::pos2(c.x, c.y - r * 0.55_f32),
                    egui::pos2(c.x, c.y + r * 0.35_f32),
                ],
                stroke,
            );
            paint_polyline(
                painter,
                vec![
                    egui::pos2(c.x - r * 0.32_f32, c.y + r * 0.05_f32),
                    egui::pos2(c.x, c.y + r * 0.42_f32),
                    egui::pos2(c.x + r * 0.32_f32, c.y + r * 0.05_f32),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - r * 0.45_f32, c.y - r * 0.55_f32),
                    egui::pos2(c.x + r * 0.45_f32, c.y - r * 0.55_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Paste => {
            let clip = egui::Rect::from_center_size(
                egui::pos2(c.x, c.y + r * 0.08_f32),
                egui::vec2(r * 1.1_f32, r * 1.25_f32),
            );
            painter.rect_stroke(clip, egui::Rounding::same(2.0_f32), stroke);
            let head = egui::Rect::from_center_size(
                egui::pos2(c.x, c.y - r * 0.48_f32),
                egui::vec2(r * 0.55_f32, r * 0.28_f32),
            );
            painter.rect_stroke(head, egui::Rounding::same(1.5_f32), stroke);
        }
        ChromeIcon::Search => {
            painter.circle_stroke(
                egui::pos2(c.x - r * 0.12_f32, c.y - r * 0.12_f32),
                r * 0.42_f32,
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x + r * 0.18_f32, c.y + r * 0.18_f32),
                    egui::pos2(c.x + r * 0.55_f32, c.y + r * 0.55_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Folder => {
            let body = egui::Rect::from_min_max(
                egui::pos2(c.x - r * 0.62_f32, c.y - r * 0.18_f32),
                egui::pos2(c.x + r * 0.62_f32, c.y + r * 0.55_f32),
            );
            painter.rect_stroke(body, egui::Rounding::same(2.0_f32), stroke);
            paint_polyline(
                painter,
                vec![
                    egui::pos2(c.x - r * 0.62_f32, c.y - r * 0.18_f32),
                    egui::pos2(c.x - r * 0.62_f32, c.y - r * 0.42_f32),
                    egui::pos2(c.x - r * 0.05_f32, c.y - r * 0.42_f32),
                    egui::pos2(c.x + r * 0.12_f32, c.y - r * 0.18_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Download => {
            painter.line_segment(
                [
                    egui::pos2(c.x, c.y - r * 0.55_f32),
                    egui::pos2(c.x, c.y + r * 0.25_f32),
                ],
                stroke,
            );
            paint_polyline(
                painter,
                vec![
                    egui::pos2(c.x - r * 0.32_f32, c.y - r * 0.02_f32),
                    egui::pos2(c.x, c.y + r * 0.32_f32),
                    egui::pos2(c.x + r * 0.32_f32, c.y - r * 0.02_f32),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - r * 0.48_f32, c.y + r * 0.55_f32),
                    egui::pos2(c.x + r * 0.48_f32, c.y + r * 0.55_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Upload => {
            painter.line_segment(
                [
                    egui::pos2(c.x, c.y + r * 0.55_f32),
                    egui::pos2(c.x, c.y - r * 0.25_f32),
                ],
                stroke,
            );
            paint_polyline(
                painter,
                vec![
                    egui::pos2(c.x - r * 0.32_f32, c.y + r * 0.02_f32),
                    egui::pos2(c.x, c.y - r * 0.32_f32),
                    egui::pos2(c.x + r * 0.32_f32, c.y + r * 0.02_f32),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - r * 0.48_f32, c.y + r * 0.55_f32),
                    egui::pos2(c.x + r * 0.48_f32, c.y + r * 0.55_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Check => {
            paint_polyline(
                painter,
                vec![
                    egui::pos2(c.x - r * 0.45_f32, c.y + r * 0.02_f32),
                    egui::pos2(c.x - r * 0.08_f32, c.y + r * 0.42_f32),
                    egui::pos2(c.x + r * 0.52_f32, c.y - r * 0.38_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Trash => {
            painter.line_segment(
                [
                    egui::pos2(c.x - r * 0.42_f32, c.y - r * 0.28_f32),
                    egui::pos2(c.x + r * 0.42_f32, c.y - r * 0.28_f32),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - r * 0.18_f32, c.y - r * 0.42_f32),
                    egui::pos2(c.x + r * 0.18_f32, c.y - r * 0.42_f32),
                ],
                stroke,
            );
            paint_polyline(
                painter,
                vec![
                    egui::pos2(c.x - r * 0.35_f32, c.y - r * 0.28_f32),
                    egui::pos2(c.x - r * 0.28_f32, c.y + r * 0.55_f32),
                    egui::pos2(c.x + r * 0.28_f32, c.y + r * 0.55_f32),
                    egui::pos2(c.x + r * 0.35_f32, c.y - r * 0.28_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Edit => {
            paint_polyline(
                painter,
                vec![
                    egui::pos2(c.x - r * 0.45_f32, c.y + r * 0.45_f32),
                    egui::pos2(c.x - r * 0.35_f32, c.y + r * 0.15_f32),
                    egui::pos2(c.x + r * 0.35_f32, c.y - r * 0.55_f32),
                    egui::pos2(c.x + r * 0.55_f32, c.y - r * 0.35_f32),
                    egui::pos2(c.x - r * 0.15_f32, c.y + r * 0.35_f32),
                    egui::pos2(c.x - r * 0.45_f32, c.y + r * 0.45_f32),
                ],
                stroke,
            );
        }
        ChromeIcon::Copy => {
            let back = egui::Rect::from_min_max(
                egui::pos2(c.x - r * 0.15_f32, c.y - r * 0.55_f32),
                egui::pos2(c.x + r * 0.55_f32, c.y + r * 0.25_f32),
            );
            painter.rect_stroke(back, egui::Rounding::same(1.5_f32), stroke);
            let front = egui::Rect::from_min_max(
                egui::pos2(c.x - r * 0.55_f32, c.y - r * 0.25_f32),
                egui::pos2(c.x + r * 0.15_f32, c.y + r * 0.55_f32),
            );
            painter.rect_stroke(front, egui::Rounding::same(1.5_f32), stroke);
        }
        ChromeIcon::Cloud => {
            painter.circle_stroke(
                egui::pos2(c.x - r * 0.22_f32, c.y + r * 0.05_f32),
                r * 0.38_f32,
                stroke,
            );
            painter.circle_stroke(
                egui::pos2(c.x + r * 0.28_f32, c.y + r * 0.08_f32),
                r * 0.32_f32,
                stroke,
            );
            painter.circle_stroke(
                egui::pos2(c.x + r * 0.02_f32, c.y - r * 0.22_f32),
                r * 0.35_f32,
                stroke,
            );
        }
        ChromeIcon::Settings => {
            painter.circle_stroke(c, r * 0.45_f32, stroke);
            for i in 0..6 {
                let angle = i as f32 * (std::f32::consts::TAU / 6.0_f32);
                let inner = egui::pos2(
                    c.x + r * 0.48_f32 * angle.cos(),
                    c.y + r * 0.48_f32 * angle.sin(),
                );
                let outer = egui::pos2(
                    c.x + r * 0.76_f32 * angle.cos(),
                    c.y + r * 0.76_f32 * angle.sin(),
                );
                painter.line_segment([inner, outer], stroke);
            }
        }
    }
}

fn radius_or_min(val: f32) -> f32 {
    val.max(1.0_f32)
}

pub fn chrome_icon_button(
    ui: &mut egui::Ui,
    icon: ChromeIcon,
    size: f32,
    tooltip: &str,
    selected: bool,
    enabled: bool,
    accent: egui::Color32,
) -> egui::Response {
    let desired = egui::vec2(size, size);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(desired, sense);

    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let fill = if !enabled {
            egui::Color32::TRANSPARENT
        } else if selected {
            accent.gamma_multiply(0.18_f32)
        } else if response.is_pointer_button_down_on() {
            visuals.widgets.active.bg_fill
        } else if response.hovered() {
            visuals.widgets.hovered.bg_fill
        } else {
            egui::Color32::TRANSPARENT
        };

        let rounding = egui::Rounding::same(6.0_f32);
        if fill != egui::Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, rounding, fill);
        }
        if selected && enabled {
            ui.painter().rect_stroke(
                rect,
                rounding,
                egui::Stroke::new(1.0_f32, accent.gamma_multiply(0.65_f32)),
            );
        }

        let tint = if !enabled {
            visuals.text_color().gamma_multiply(0.35_f32)
        } else if selected {
            accent
        } else if response.hovered() {
            visuals.strong_text_color()
        } else {
            visuals.text_color()
        };

        let icon_rect = rect.shrink(size * 0.22_f32);
        paint_chrome_icon(ui.painter(), icon_rect, icon, tint);
    }

    response.on_hover_text(tooltip)
}
