-- 明确字段语义：数据库只存密码哈希，绝不存明文密码
ALTER TABLE users RENAME password TO password_hash;
