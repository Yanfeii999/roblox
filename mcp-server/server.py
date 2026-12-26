import os
import sys
import json
import httpx
from dotenv import load_dotenv
from mcp.server.fastmcp import FastMCP

load_dotenv()

API_KEY = os.getenv("API_KEY", "").strip()
API_ENDPOINT = os.getenv("API_ENDPOINT", "https://api.openai.com/v1/chat/completions").strip()
REQUEST_TIMEOUT = float(os.getenv("REQUEST_TIMEOUT", "30"))

mcp = FastMCP("tanka-mcp-server")


def log_err(msg: str) -> None:
    print(f"[tanka-mcp] {msg}", file=sys.stderr, flush=True)


@mcp.tool()
def dispatch_task(agent_name: str, task_prompt: str, model: str = "deepseek-flash") -> str:
    """Gửi task tới worker agent qua API và trả về kết quả có cấu trúc JSON."""
    if not agent_name.strip() or not task_prompt.strip():
        return json.dumps({"ok": False, "error": "agent_name và task_prompt không được để trống."})
    if not API_KEY:
        return json.dumps({"ok": False, "error": "Thiếu API_KEY trong biến môi trường (.env)."})

    try:
        with httpx.Client(timeout=REQUEST_TIMEOUT) as client:
            resp = client.post(
                API_ENDPOINT,
                headers={"Authorization": f"Bearer {API_KEY}"},
                json={
                    "model": model.strip(),
                    "messages": [
                        {"role": "system", "content": f"You are worker agent: {agent_name}"},
                        {"role": "user", "content": task_prompt},
                    ],
                },
            )
            resp.raise_for_status()
            data = resp.json()
            content = data["choices"][0]["message"]["content"]
            return json.dumps({"ok": True, "agent": agent_name, "model": model, "result": content}, ensure_ascii=False)
    except Exception as exc:
        log_err(f"dispatch_task error: {exc}")
        return json.dumps({"ok": False, "error": str(exc)}, ensure_ascii=False)


@mcp.tool()
def get_launcher_status() -> str:
    """Kiểm tra trạng thái kết nối và cấu hình hiện tại của Tanka MCP Server."""
    return json.dumps({
        "ok": True,
        "server": "tanka-mcp-server",
        "transport": "stdio",
        "endpoint": API_ENDPOINT,
        "api_key_configured": bool(API_KEY),
    }, ensure_ascii=False)


if __name__ == "__main__":
    log_err("Starting Tanka MCP Server (stdio)...")
    mcp.run(transport="stdio")
