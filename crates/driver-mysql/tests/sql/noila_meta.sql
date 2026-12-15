-- The noila_meta database for the metadata tests (tests/int_metadata.rs, ADR-0024): one object of each kind, the
-- column defaults that MySQL and MariaDB report differently, every kind of index part, and foreign keys within a
-- database and to another one. The test loads it as root, then adds the objects that only one flavor has.
-- Change it together with tests/int_metadata.rs and src/metadata/tests.rs. `pnpm manual:servers` loads it too
-- (crates/test-support/src/manual.rs), for the manual test scripts in docs/manual-tests.
SET NAMES utf8mb4;

CREATE DATABASE noila_meta CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;
CREATE DATABASE noila_empty;
USE noila_meta;

CREATE TABLE customers (
  id INT NOT NULL AUTO_INCREMENT,
  email VARCHAR(255) NOT NULL,
  name VARCHAR(100) NULL,
  status ENUM('active', 'blocked') NOT NULL DEFAULT 'active',
  note VARCHAR(50) NULL DEFAULT 'it''s a \\ "note"',
  multi VARCHAR(20) NULL DEFAULT 'a\nb\tc\0d\re',
  empty_note VARCHAR(10) NOT NULL DEFAULT '',
  null_text VARCHAR(10) NULL DEFAULT 'NULL',
  score DECIMAL(5,2) NOT NULL DEFAULT 1.50,
  rank_no INT NULL DEFAULT -3,
  flags BIT(3) NOT NULL DEFAULT b'101',
  born YEAR NULL DEFAULT 2000,
  code VARBINARY(4) NULL DEFAULT x'7A7B',
  created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
  changed_at DATETIME(3) NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
  starts DATE NOT NULL DEFAULT '2026-01-01',
  token CHAR(36) NOT NULL DEFAULT (uuid()),
  email_domain VARCHAR(255) GENERATED ALWAYS AS (substring_index(email, '@', -1)) VIRTUAL,
  bio TEXT NULL,
  PRIMARY KEY (id),
  UNIQUE KEY customers_email (email),
  KEY customers_name_prefix (name(10)),
  KEY customers_status_created (status, created_at DESC)
) ENGINE = InnoDB;

CREATE TABLE orders (
  customer_id INT NOT NULL,
  number INT NOT NULL,
  total DECIMAL(10,2) NOT NULL,
  PRIMARY KEY (customer_id, number),
  -- For order_lines_order, whose columns are not in the primary key's order. MySQL 8.4 needs it to be unique.
  UNIQUE KEY orders_number_customer (number, customer_id),
  CONSTRAINT orders_customer FOREIGN KEY (customer_id) REFERENCES customers (id) ON DELETE CASCADE
) ENGINE = InnoDB;

CREATE TABLE order_lines (
  customer_id INT NOT NULL,
  number INT NOT NULL,
  line INT NOT NULL,
  product VARCHAR(50) NOT NULL,
  PRIMARY KEY (customer_id, number, line),
  CONSTRAINT order_lines_order FOREIGN KEY (number, customer_id) REFERENCES orders (number, customer_id)
) ENGINE = InnoDB;

-- A foreign key to another database. The referenced columns must be indexed in key order.
CREATE TABLE links (
  texts_id INT NOT NULL,
  CONSTRAINT links_texts FOREIGN KEY (texts_id) REFERENCES noila_fixture.texts (id)
) ENGINE = InnoDB;

-- Binary defaults that start with a zero byte or are not text: some servers report them wrongly in
-- information_schema (KI-32).
CREATE TABLE binary_defaults (
  id INT NOT NULL PRIMARY KEY,
  zero_first VARBINARY(4) NULL DEFAULT x'00ABCD',
  high_bytes VARBINARY(4) NULL DEFAULT x'ABCD'
) ENGINE = InnoDB;

-- A name with Uzbek Latin, a backtick and a double quote.
CREATE TABLE `oʻquvchi ``ism`` "x"` (id INT NOT NULL PRIMARY KEY) ENGINE = InnoDB;

CREATE VIEW active_customers AS SELECT id, email FROM customers WHERE status = 'active';
CREATE VIEW `big orders` AS SELECT customer_id, number FROM orders WHERE total > 100;

-- A procedure and a function with the same name: names are unique only within a kind.
CREATE PROCEDURE customer_count(OUT total INT) READS SQL DATA SELECT COUNT(*) INTO total FROM customers;
CREATE FUNCTION customer_count() RETURNS INT READS SQL DATA RETURN (SELECT COUNT(*) FROM customers);
CREATE PROCEDURE reset_scores() MODIFIES SQL DATA UPDATE customers SET score = 0;

CREATE TRIGGER customers_lowercase_email BEFORE INSERT ON customers FOR EACH ROW SET NEW.email = LOWER(NEW.email);

-- Disabled, so that it never runs.
CREATE EVENT purge_blocked ON SCHEDULE EVERY 1 DAY DISABLE DO DELETE FROM customers WHERE status = 'blocked';
