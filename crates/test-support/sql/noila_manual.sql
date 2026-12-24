-- The noila_manual database: the tables that the maintainer edits, copies and looks at in the manual test script of
-- v0.3 (docs/manual-tests/v0.3.md). `pnpm manual:servers` loads it into every server (src/manual.rs), which adds the
-- image of `documents`. The script names these rows; change them together.
SET NAMES utf8mb4;

CREATE DATABASE noila_manual CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;
USE noila_manual;

CREATE TABLE people (
  id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,
  name VARCHAR(50) NOT NULL,
  email VARCHAR(100) NULL UNIQUE,
  balance DECIMAL(10,2) NOT NULL DEFAULT 0,
  joined DATE NULL,
  note VARCHAR(200) NULL
) ENGINE = InnoDB;

INSERT INTO people (id, name, email, balance, joined, note) VALUES
  (1, 'Aziza', 'aziza@example.com', 120.50, '2026-01-15', NULL),
  (2, 'Bobur', 'bobur@example.com', 75.00, '2026-02-03', ''),
  (3, 'Dilnoza', 'dilnoza@example.com', 300.25, '2026-02-20', 'NULL'),
  (4, 'Ғайрат', 'gayrat@example.com', 0.00, '2026-03-11', 'Ўзбекча изоҳ'),
  (5, 'Oʻgʻiloy', 'ogiloy@example.com', 42.10, '2026-04-07', 'Oʻzbekcha izoh'),
  (6, 'Иван', 'ivan@example.com', 1000.00, '2026-05-25', 'Заметка по-русски'),
  (7, 'Sardor', NULL, -15.75, NULL, 'no email'),
  (8, 'Malika', 'malika@example.com', 60.00, '2026-07-30', 'comma, "quotes" and a\nsecond line'),
  (9, 'Timur', 'timur@example.com', 5.00, '2026-09-01', '😀'),
  (10, 'Zarina', 'zarina@example.com', 99999999.99, '2026-12-12', NULL);

CREATE TABLE documents (
  id INT NOT NULL PRIMARY KEY,
  title VARCHAR(50) NOT NULL,
  settings JSON NULL,
  body LONGTEXT NULL,
  picture LONGBLOB NULL
) ENGINE = InnoDB;

INSERT INTO documents VALUES
  (1, 'picture', '{"name": "Noila", "tags": ["a", "b"], "big": 12345678901234567890}', 'short text', NULL),
  (2, 'long text', '[]', REPEAT('This is one line of a long text.\n', 2000), REPEAT(UNHEX('00FF10'), 1000)),
  (3, 'empty', NULL, NULL, NULL);
