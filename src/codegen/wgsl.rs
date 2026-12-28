use std::fmt::Write;

use crate::codegen::{Op, SDFProgram};

impl SDFProgram {
    /// Writes the program as a WGSL function, `sdf(p: vec3f) -> f32`
    #[must_use]
    pub fn to_wgsl(&self) -> String {
        let mut text = String::from("fn sdf(p: vec3f) -> f32 {\n");
        for (i, op) in self.ops.iter().enumerate() {
            let value = match op {
                Op::X => "p.x".to_string(),
                Op::Y => "p.y".to_string(),
                Op::Z => "p.z".to_string(),
                // Debug always writes a decimal point or an exponent
                Op::Const(bits) => format!("{:?}f", f32::from_bits(*bits)),
                Op::Add(a, b) => format!("{a} + {b}"),
                Op::Sub(a, b) => format!("{a} - {b}"),
                Op::Mul(a, b) => format!("{a} * {b}"),
                Op::Min(a, b) => format!("min({a}, {b})"),
                Op::Max(a, b) => format!("max({a}, {b})"),
                Op::Neg(a) => format!("-{a}"),
                Op::Abs(a) => format!("abs({a})"),
                Op::Sqrt(a) => format!("sqrt({a})"),
            };
            writeln!(text, "    let v{i} = {value};").expect("writing to a String cannot fail");
        }
        writeln!(text, "    return {};\n}}", self.result).expect("writing to a String cannot fail");
        text
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        codegen::generate,
        evaluation::{Primitive, Sphere},
    };

    #[test]
    fn writes_ops_as_wgsl() {
        let Ok(prog) = generate(&Primitive::Sphere(Sphere { radius: 2.0 }).into());
        assert_eq!(
            prog.to_wgsl(),
            "fn sdf(p: vec3f) -> f32 {
    let v0 = p.x;
    let v1 = p.y;
    let v2 = p.z;
    let v3 = v0 * v0;
    let v4 = v1 * v1;
    let v5 = v2 * v2;
    let v6 = v3 + v4;
    let v7 = v6 + v5;
    let v8 = sqrt(v7);
    let v9 = 2.0f;
    let v10 = v8 - v9;
    return v10;
}
"
        );
    }
}
