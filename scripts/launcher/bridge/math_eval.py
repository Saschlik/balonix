"""Pure math expression evaluator and unit converter for Balonix Launcher."""

from __future__ import annotations

import ast
import math
import operator
import re

_SAFE_OPS = {
    ast.Add: operator.add,
    ast.Sub: operator.sub,
    ast.Mult: operator.mul,
    ast.Div: operator.truediv,
    ast.Pow: operator.pow,
    ast.Mod: operator.mod,
    ast.USub: operator.neg,
    ast.UAdd: operator.pos,
}

_SAFE_FUNCS = {
    "sqrt": math.sqrt,
    "sin": math.sin,
    "cos": math.cos,
    "tan": math.tan,
    "log": math.log,
    "log10": math.log10,
    "abs": abs,
    "pi": math.pi,
    "e": math.e,
    "pow": pow,
    "round": round,
}


def _eval_ast(node):
    if isinstance(node, ast.Expression):
        return _eval_ast(node.body)
    if isinstance(node, ast.Constant):
        if isinstance(node.value, (int, float)):
            return node.value
        raise ValueError("Only numeric constants allowed")
    if isinstance(node, ast.Name):
        if node.id in _SAFE_FUNCS and isinstance(_SAFE_FUNCS[node.id], (int, float)):
            return _SAFE_FUNCS[node.id]
        raise ValueError(f"Unknown variable: {node.id}")
    if isinstance(node, ast.BinOp):
        op = _SAFE_OPS.get(type(node.op))
        if not op:
            raise ValueError("Operator not allowed")
        left = _eval_ast(node.left)
        right = _eval_ast(node.right)
        if type(node.op) is ast.Pow and (abs(right) > 1000 or abs(left) > 1000000):
            raise ValueError("Power operation too large")
        return op(left, right)
    if isinstance(node, ast.UnaryOp):
        op = _SAFE_OPS.get(type(node.op))
        if not op:
            raise ValueError("Unary operator not allowed")
        return op(_eval_ast(node.operand))
    if isinstance(node, ast.Call):
        if (
            isinstance(node.func, ast.Name)
            and node.func.id in _SAFE_FUNCS
            and callable(_SAFE_FUNCS[node.func.id])
        ):
            args = [_eval_ast(a) for a in node.args]
            return _SAFE_FUNCS[node.func.id](*args)
        raise ValueError("Function call not allowed")
    raise ValueError(f"Unsupported syntax: {type(node)}")


def convert_units(val, src_unit, dst_unit):
    src = src_unit.lower().rstrip("s")
    dst = dst_unit.lower().rstrip("s")

    # Storage
    bytes_map = {"b": 1, "kb": 1024, "mb": 1024**2, "gb": 1024**3, "tb": 1024**4}
    if src in bytes_map and dst in bytes_map:
        bytes_val = val * bytes_map[src]
        return bytes_val / bytes_map[dst]

    # Distance (meters base)
    dist_map = {
        "mm": 0.001,
        "cm": 0.01,
        "m": 1.0,
        "km": 1000.0,
        "mi": 1609.344,
        "ft": 0.3048,
        "in": 0.0254,
    }
    if src in dist_map and dst in dist_map:
        m_val = val * dist_map[src]
        return m_val / dist_map[dst]

    # Mass (grams base)
    mass_map = {
        "mg": 0.001,
        "g": 1.0,
        "kg": 1000.0,
        "lb": 453.59237,
        "lbs": 453.59237,
        "oz": 28.349523,
    }
    if src in mass_map and dst in mass_map:
        g_val = val * mass_map[src]
        return g_val / mass_map[dst]

    # Temperature
    if src in ["c", "°c"] and dst in ["f", "°f"]:
        return (val * 9 / 5) + 32
    if src in ["f", "°f"] and dst in ["c", "°c"]:
        return (val - 32) * 5 / 9
    if src in ["c", "°c"] and dst in ["k", "°k"]:
        return val + 273.15
    if src in ["k", "°k"] and dst in ["c", "°c"]:
        return val - 273.15

    # Currency (approx EUR base)
    curr_map = {"eur": 1.0, "usd": 1.08, "gbp": 0.85, "chf": 0.95, "jpy": 165.0}
    if src in curr_map and dst in curr_map:
        eur_val = val / curr_map[src]
        return eur_val * curr_map[dst]

    return None


def try_eval_math(query):
    q = query.strip()
    if not q:
        return None

    # Percentages: "15% of 80" or "20% off 100"
    pct_match = re.match(r"^([\d\.]+)\%\s*(of|off)\s*([\d\.]+)$", q, re.IGNORECASE)
    if pct_match:
        pct = float(pct_match.group(1))
        op = pct_match.group(2).lower()
        base = float(pct_match.group(3))
        if op == "of":
            res = (pct / 100.0) * base
        else:
            res = base - ((pct / 100.0) * base)
        res_str = f"{res:g}"
        return [{
            "id": -1,
            "name": f"= {res_str}",
            "description": f"Ergebnis kopieren: {q} = {res_str}",
            "exec": f"copy:{res_str}",
            "icon": "🧮",
            "is_calc": True,
        }]

    # Unit conversions: "100 eur in usd", "10 gb in mb", "5 km in mi", "32 c in f"
    unit_match = re.match(
        r"^([\d\.]+)\s*([a-zA-Z°]+)\s+(?:in|to|nach)\s+([a-zA-Z°]+)$",
        q,
        re.IGNORECASE,
    )
    if unit_match:
        val = float(unit_match.group(1))
        src_unit = unit_match.group(2)
        dst_unit = unit_match.group(3)
        converted = convert_units(val, src_unit, dst_unit)
        if converted is not None:
            res_str = f"{converted:.4g}".rstrip("0").rstrip(".")
            return [{
                "id": -1,
                "name": f"= {res_str} {dst_unit.upper()}",
                "description": f"Ergebnis kopieren: {val} {src_unit} = {res_str} {dst_unit}",
                "exec": f"copy:{res_str} {dst_unit.upper()}",
                "icon": "🧮",
                "is_calc": True,
            }]

    # Math expressions
    if re.search(r"[\+\-\*\/\^\%]", q) or any(
        fn in q.lower() for fn in ["sqrt", "sin", "cos", "tan", "log", "abs", "pi"]
    ):
        clean_q = q.replace("^", "**").replace("×", "*").replace("÷", "/")
        try:
            tree = ast.parse(clean_q, mode="eval")
            res = _eval_ast(tree)
            if isinstance(res, (int, float)):
                res_str = f"{res:g}"
                return [{
                    "id": -1,
                    "name": f"= {res_str}",
                    "description": f"Ergebnis kopieren: {q} = {res_str}",
                    "exec": f"copy:{res_str}",
                    "icon": "🧮",
                    "is_calc": True,
                }]
        except Exception:
            pass
    return None
