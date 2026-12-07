-- 演进历史示例：早期单独存 salt 列
ALTER TABLE users ADD COLUMN salt TEXT NOT NULL;
