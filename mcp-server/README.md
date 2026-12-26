# Tanka MCP Server

MCP Server chuẩn `stdio` kết nối Agent điều phối với Tanka / worker API.

## Cài đặt & Chạy thử
```bash
cd mcp-server
pip install -r requirements.txt
copy .env.example .env
python server.py
```

## Khai báo trong cấu hình MCP Client
```json
{
  "mcpServers": {
    "tanka-mcp": {
      "command": "python",
      "args": ["C:/Users/ADMIN/Downloads/Roblox.Account.Manager.3.7.2/mcp-server/server.py"]
    }
  }
}
```
