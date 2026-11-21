use bevy::prelude::*;

#[derive(Debug, Clone, Copy)]
pub struct MultilaterationResult {
    pub position: Vec2,
    pub residual_error: f32,
    pub num_anchors: usize,
}

/// Solves 2D multilateration from anchor positions and measured ranges.
/// When num_anchors >= 3, performs linearized least squares followed by Gauss-Newton refinement.
/// When num_anchors == 2, returns mid-point between circle intersections.
/// When num_anchors == 1, returns circle boundary estimate.
pub fn solve_multilateration(measurements: &[(Vec2, f32)]) -> Option<MultilaterationResult> {
    if measurements.is_empty() {
        return None;
    }

    if measurements.len() == 1 {
        let (a0, r0) = measurements[0];
        // Cannot uniquely determine 2D position with 1 anchor
        return Some(MultilaterationResult {
            position: a0 + Vec2::new(r0, 0.0),
            residual_error: 0.0,
            num_anchors: 1,
        });
    }

    if measurements.len() == 2 {
        let (p1, r1) = measurements[0];
        let (p2, r2) = measurements[1];
        let d = p1.distance(p2);
        if d < 1e-4 {
            return Some(MultilaterationResult {
                position: p1,
                residual_error: (r1 - r2).abs(),
                num_anchors: 2,
            });
        }
        // Approximate midpoint of intersection
        let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
        let p_mid = p1 + (p2 - p1) * (a / d);
        return Some(MultilaterationResult {
            position: p_mid,
            residual_error: 0.0,
            num_anchors: 2,
        });
    }

    // N >= 3: Linearized Least Squares relative to first anchor
    let (p0, r0) = measurements[0];
    let n = measurements.len() - 1;

    // Build system A * [x, y]^T = b
    let mut ata = [[0.0f32; 2]; 2];
    let mut atb = [0.0f32; 2];

    for i in 1..=n {
        let (pi, ri) = measurements[i];
        let a_row = [2.0 * (pi.x - p0.x), 2.0 * (pi.y - p0.y)];
        let b_val = (r0 * r0 - ri * ri) + (pi.x * pi.x - p0.x * p0.x) + (pi.y * pi.y - p0.y * p0.y);

        ata[0][0] += a_row[0] * a_row[0];
        ata[0][1] += a_row[0] * a_row[1];
        ata[1][0] += a_row[1] * a_row[0];
        ata[1][1] += a_row[1] * a_row[1];

        atb[0] += a_row[0] * b_val;
        atb[1] += a_row[1] * b_val;
    }

    let det = ata[0][0] * ata[1][1] - ata[0][1] * ata[1][0];
    if det.abs() < 1e-6 {
        // Degenerate geometry (e.g. collinear anchors)
        return None;
    }

    let inv_det = 1.0 / det;
    let mut pos = Vec2::new(
        (ata[1][1] * atb[0] - ata[0][1] * atb[1]) * inv_det,
        (-ata[1][0] * atb[0] + ata[0][0] * atb[1]) * inv_det,
    );

    // Refine with 4 Gauss-Newton iterations
    for _ in 0..4 {
        let mut jtj = [[0.0f32; 2]; 2];
        let mut jtr = [0.0f32; 2];

        for &(pi, ri) in measurements {
            let dist = pos.distance(pi).max(1e-3);
            let diff = dist - ri;
            let jx = (pos.x - pi.x) / dist;
            let jy = (pos.y - pi.y) / dist;

            jtj[0][0] += jx * jx;
            jtj[0][1] += jx * jy;
            jtj[1][0] += jy * jx;
            jtj[1][1] += jy * jy;

            jtr[0] += jx * diff;
            jtr[1] += jy * diff;
        }

        let gn_det = jtj[0][0] * jtj[1][1] - jtj[0][1] * jtj[1][0];
        if gn_det.abs() > 1e-6 {
            let inv_gn = 1.0 / gn_det;
            let delta = Vec2::new(
                (jtj[1][1] * jtr[0] - jtj[0][1] * jtr[1]) * inv_gn,
                (-jtj[1][0] * jtr[0] + jtj[0][0] * jtr[1]) * inv_gn,
            );
            pos -= delta;
        }
    }

    // Compute residual error
    let mut sum_sq_err = 0.0;
    for &(pi, ri) in measurements {
        let err = pos.distance(pi) - ri;
        sum_sq_err += err * err;
    }
    let residual_error = (sum_sq_err / measurements.len() as f32).sqrt();

    Some(MultilaterationResult {
        position: pos,
        residual_error,
        num_anchors: measurements.len(),
    })
}
