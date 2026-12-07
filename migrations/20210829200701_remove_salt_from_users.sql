-- 采用 PHC 标准格式（将算法、参数、盐值与哈希编码在同一字符串中）后移除冗余 salt 列
ALTER TABLE users DROP COLUMN salt;
