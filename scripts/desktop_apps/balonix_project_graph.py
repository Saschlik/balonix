#!/usr/bin/env python3
"""
BalonixOS — Temporal Co-Occurrence Project-Graph Engine (Level 2/3)
Tracks temporal associations, co-occurrences, and workspaces between projects,
files, and tools in a local SQLite database (~/.local/share/balonix/project_graph.sqlite).

100% Clean-Room Implementation under the MIT License.
Zero external pip dependencies (uses Python standard library sqlite3).
"""

import os
import sys
import json
import time
import sqlite3
import argparse
from pathlib import Path


def get_db_path(custom_home: str = None) -> Path:
    home = custom_home or os.environ.get("HOME") or os.path.expanduser("~")
    balonix_dir = Path(home) / ".local" / "share" / "balonix"
    balonix_dir.mkdir(parents=True, exist_ok=True)
    return balonix_dir / "project_graph.sqlite"


def get_db_connection(db_path: Path) -> sqlite3.Connection:
    conn = sqlite3.connect(str(db_path), timeout=5.0)
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA journal_mode = WAL")
    conn.execute("PRAGMA synchronous = NORMAL")
    conn.execute("PRAGMA foreign_keys = ON")
    init_schema(conn)
    return conn


def init_schema(conn: sqlite3.Connection):
    with conn:
        conn.executescript("""
            CREATE TABLE IF NOT EXISTS nodes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                node_type TEXT NOT NULL,          -- 'project', 'file', 'app', 'tag'
                identifier TEXT NOT NULL UNIQUE,  -- canonical path or app_id/tool name
                display_name TEXT NOT NULL,
                metadata_json TEXT DEFAULT '{}',
                created_at INTEGER NOT NULL,
                last_seen_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS edges (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                source_id INTEGER NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
                target_id INTEGER NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
                relation TEXT NOT NULL,           -- 'co_occurs', 'child_of', 'edited_with'
                weight REAL DEFAULT 1.0,
                last_co_occurred_at INTEGER NOT NULL,
                UNIQUE(source_id, target_id, relation)
            );

            CREATE TABLE IF NOT EXISTS sessions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                active_project TEXT,
                active_app TEXT,
                active_file TEXT,
                details_json TEXT DEFAULT '{}'
            );

            CREATE INDEX IF NOT EXISTS idx_nodes_type ON nodes(node_type);
            CREATE INDEX IF NOT EXISTS idx_edges_source ON edges(source_id);
            CREATE INDEX IF NOT EXISTS idx_edges_target ON edges(target_id);
            CREATE INDEX IF NOT EXISTS idx_edges_weight ON edges(weight DESC);
            CREATE INDEX IF NOT EXISTS idx_sessions_timestamp ON sessions(timestamp DESC);
        """)


def normalize_identifier(raw: str) -> str:
    cleaned = raw.strip()
    if cleaned.startswith("~"):
        cleaned = os.path.expanduser(cleaned)
    p = Path(cleaned)
    if p.exists():
        try:
            return str(p.resolve())
        except Exception:
            return str(p)
    return cleaned


def detect_node_type(identifier: str) -> tuple[str, str]:
    """Returns (node_type, display_name)."""
    p = Path(identifier)
    if p.exists():
        if p.is_dir():
            return "project", p.name or str(p)
        return "file", p.name or str(p)
    
    # If not a physical path, treat as app or tool
    if "/" in identifier:
        return "file", p.name or identifier
    return "app", identifier


def upsert_node(conn: sqlite3.Connection, identifier: str, node_type: str = None, display_name: str = None) -> int:
    now = int(time.time())
    canonical_id = normalize_identifier(identifier)
    
    cur = conn.execute("SELECT id, last_seen_at FROM nodes WHERE identifier = ?", (canonical_id,))
    row = cur.fetchone()
    if row:
        node_id = row["id"]
        conn.execute("UPDATE nodes SET last_seen_at = ? WHERE id = ?", (now, node_id))
        return node_id
    
    detected_type, detected_name = detect_node_type(canonical_id)
    final_type = node_type or detected_type
    final_name = display_name or detected_name
    
    cur = conn.execute(
        """
        INSERT INTO nodes (node_type, identifier, display_name, metadata_json, created_at, last_seen_at)
        VALUES (?, ?, ?, '{}', ?, ?)
        """,
        (final_type, canonical_id, final_name, now, now)
    )
    return cur.lastrowid


def record_co_occurrence(conn: sqlite3.Connection, items: list[str], relation: str = "co_occurs"):
    """
    Given a list of simultaneously active items (e.g. project path, opened file, tool/app),
    ensures nodes exist and records/strengthens undirected co-occurrence edges between all pairs.
    """
    valid_items = [normalize_identifier(x) for x in items if x and x.strip()]
    if len(valid_items) < 2:
        # If single item, at least upsert the node
        for it in valid_items:
            upsert_node(conn, it)
        conn.commit()
        return

    now = int(time.time())
    node_ids = [upsert_node(conn, it) for it in valid_items]

    with conn:
        for i in range(len(node_ids)):
            for j in range(i + 1, len(node_ids)):
                id_a, id_b = sorted([node_ids[i], node_ids[j]])
                
                # Check existing edge
                cur = conn.execute(
                    "SELECT id, weight FROM edges WHERE source_id = ? AND target_id = ? AND relation = ?",
                    (id_a, id_b, relation)
                )
                row = cur.fetchone()
                if row:
                    new_weight = float(row["weight"]) + 1.0
                    conn.execute(
                        "UPDATE edges SET weight = ?, last_co_occurred_at = ? WHERE id = ?",
                        (new_weight, now, row["id"])
                    )
                else:
                    conn.execute(
                        """
                        INSERT INTO edges (source_id, target_id, relation, weight, last_co_occurred_at)
                        VALUES (?, ?, ?, 1.0, ?)
                        """,
                        (id_a, id_b, relation, now)
                    )


def get_related_artifacts(conn: sqlite3.Connection, target: str, limit: int = 5, filter_type: str = None) -> list[dict]:
    """Finds top co-occurring nodes connected to the given target identifier."""
    canonical_id = normalize_identifier(target)
    cur = conn.execute("SELECT id FROM nodes WHERE identifier = ? OR display_name = ?", (canonical_id, target))
    row = cur.fetchone()
    if not row:
        # Substring / fuzzy match fallback
        cur = conn.execute(
            "SELECT id FROM nodes WHERE identifier LIKE ? OR display_name LIKE ? ORDER BY last_seen_at DESC LIMIT 1",
            (f"%{target}%", f"%{target}%")
        )
        row = cur.fetchone()
        if not row:
            return []

    node_id = row["id"]
    query = """
        SELECT 
            n.id, n.node_type, n.identifier, n.display_name, n.last_seen_at,
            e.relation, e.weight, e.last_co_occurred_at
        FROM edges e
        JOIN nodes n ON (
            CASE WHEN e.source_id = ? THEN e.target_id ELSE e.source_id END = n.id
        )
        WHERE (e.source_id = ? OR e.target_id = ?)
    """
    params = [node_id, node_id, node_id]

    if filter_type:
        query += " AND n.node_type = ?"
        params.append(filter_type)

    query += " ORDER BY e.weight DESC, e.last_co_occurred_at DESC LIMIT ?"
    params.append(limit)

    cur = conn.execute(query, tuple(params))
    results = []
    for r in cur.fetchall():
        results.append({
            "id": r["id"],
            "node_type": r["node_type"],
            "identifier": r["identifier"],
            "display_name": r["display_name"],
            "relation": r["relation"],
            "weight": float(r["weight"]),
            "last_seen_at": r["last_seen_at"],
            "last_co_occurred_at": r["last_co_occurred_at"],
        })
    return results


def get_workspace_bundle(conn: sqlite3.Connection, target: str) -> dict:
    """
    Constructs a rich workspace bundle for a project or main document:
    includes top related reference files, secondary assets, and preferred tools.
    """
    canonical_id = normalize_identifier(target)
    cur = conn.execute(
        "SELECT id, node_type, identifier, display_name FROM nodes WHERE identifier = ? OR display_name = ? LIMIT 1",
        (canonical_id, target)
    )
    row = cur.fetchone()
    if not row:
        cur = conn.execute(
            "SELECT id, node_type, identifier, display_name FROM nodes WHERE identifier LIKE ? OR display_name LIKE ? ORDER BY last_seen_at DESC LIMIT 1",
            (f"%{target}%", f"%{target}%")
        )
        row = cur.fetchone()

    root_info = {
        "identifier": canonical_id,
        "display_name": Path(canonical_id).name or target,
        "node_type": detect_node_type(canonical_id)[0]
    }
    if row:
        root_info = {
            "identifier": row["identifier"],
            "display_name": row["display_name"],
            "node_type": row["node_type"]
        }

    related_files = get_related_artifacts(conn, root_info["identifier"], limit=5, filter_type="file")
    related_apps = get_related_artifacts(conn, root_info["identifier"], limit=4, filter_type="app")
    related_projects = get_related_artifacts(conn, root_info["identifier"], limit=3, filter_type="project")

    # Generate spatial recommendations based on co-occurring artifacts
    layout_recommendation = {
        "columns": 2,
        "proportions": "40% 60%",
        "left": related_files[0]["identifier"] if related_files else "",
        "center": root_info["identifier"],
        "right": related_apps[0]["identifier"] if related_apps else ""
    }
    if len(related_files) >= 1 and len(related_apps) >= 1:
        layout_recommendation = {
            "columns": 3,
            "proportions": "30% 50% 20%",
            "left": related_files[0]["identifier"],
            "center": root_info["identifier"],
            "right": related_apps[0]["identifier"]
        }

    return {
        "root": root_info,
        "related_files": related_files,
        "related_apps": related_apps,
        "related_projects": related_projects,
        "layout_recommendation": layout_recommendation
    }


def get_graph_status(conn: sqlite3.Connection) -> dict:
    cur = conn.execute("SELECT COUNT(*) as cnt FROM nodes")
    node_count = cur.fetchone()["cnt"]
    cur = conn.execute("SELECT COUNT(*) as cnt FROM edges")
    edge_count = cur.fetchone()["cnt"]
    cur = conn.execute("SELECT COUNT(*) as cnt FROM sessions")
    session_count = cur.fetchone()["cnt"]

    cur = conn.execute(
        "SELECT identifier, display_name, last_seen_at FROM nodes WHERE node_type = 'project' ORDER BY last_seen_at DESC LIMIT 5"
    )
    top_projects = [dict(r) for r in cur.fetchall()]

    return {
        "node_count": node_count,
        "edge_count": edge_count,
        "session_count": session_count,
        "recent_projects": top_projects
    }


def main():
    parser = argparse.ArgumentParser(description="BalonixOS Temporal Co-Occurrence Project-Graph")
    parser.add_argument("--home", type=str, default=None, help="Custom home directory")
    subparsers = parser.add_subparsers(dest="command", required=True)

    # init
    subparsers.add_parser("init", help="Initialize database schema")

    # record
    rec_parser = subparsers.add_parser("record", help="Record co-occurring items")
    rec_parser.add_argument("--items", nargs="+", required=True, help="List of co-occurring paths or tool names")
    rec_parser.add_argument("--relation", type=str, default="co_occurs", help="Edge relation type")

    # related
    rel_parser = subparsers.add_parser("related", help="Query related artifacts")
    rel_parser.add_argument("target", type=str, help="Target identifier or name")
    rel_parser.add_argument("--limit", type=int, default=5, help="Max results")
    rel_parser.add_argument("--type", type=str, choices=["project", "file", "app"], default=None, help="Filter node type")

    # workspace
    ws_parser = subparsers.add_parser("workspace", help="Generate workspace bundle for project")
    ws_parser.add_argument("target", type=str, help="Project or document identifier")

    # status
    subparsers.add_parser("status", help="Get graph statistics")

    args = parser.parse_args()
    db_path = get_db_path(args.home)
    conn = get_db_connection(db_path)

    try:
        if args.command == "init":
            print(json.dumps({"status": "ok", "db_path": str(db_path)}))
        elif args.command == "record":
            record_co_occurrence(conn, args.items, relation=args.relation)
            print(json.dumps({"status": "recorded", "item_count": len(args.items)}))
        elif args.command == "related":
            res = get_related_artifacts(conn, args.target, limit=args.limit, filter_type=args.type)
            print(json.dumps(res, indent=2))
        elif args.command == "workspace":
            res = get_workspace_bundle(conn, args.target)
            print(json.dumps(res, indent=2))
        elif args.command == "status":
            res = get_graph_status(conn)
            print(json.dumps(res, indent=2))
    finally:
        conn.close()


if __name__ == "__main__":
    main()
