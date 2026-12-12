-- The noila_fixture database (docs/MASTER.md section 11.2). The test harness loads it into every server of the
-- matrix with the server's own command-line client (crates/test-support/src/server.rs). Tests rely on the exact
-- rows below; change them together with crates/test-support/tests/int_harness.rs.
SET NAMES utf8mb4;

CREATE DATABASE noila_fixture CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;
USE noila_fixture;

-- One column of each data type that MySQL and MariaDB both have. Row 1 holds typical values, row 2 the limits
-- and empty values, row 3 only NULLs.
CREATE TABLE all_types (
  id INT NOT NULL PRIMARY KEY,
  c_tinyint TINYINT,
  c_tinyint_unsigned TINYINT UNSIGNED,
  c_bool BOOLEAN,
  c_smallint SMALLINT,
  c_smallint_unsigned SMALLINT UNSIGNED,
  c_mediumint MEDIUMINT,
  c_mediumint_unsigned MEDIUMINT UNSIGNED,
  c_int INT,
  c_int_unsigned INT UNSIGNED,
  c_bigint BIGINT,
  c_bigint_unsigned BIGINT UNSIGNED,
  c_decimal DECIMAL(65,30),
  c_money DECIMAL(10,2),
  c_float FLOAT,
  c_double DOUBLE,
  c_bit1 BIT(1),
  c_bit64 BIT(64),
  c_date DATE,
  c_time TIME(6),
  c_datetime DATETIME(6),
  c_timestamp TIMESTAMP(6) NULL DEFAULT NULL,
  c_year YEAR,
  c_char CHAR(10),
  c_varchar VARCHAR(255),
  c_varchar_bin VARCHAR(255) COLLATE utf8mb4_bin,
  c_latin1 VARCHAR(255) CHARACTER SET latin1,
  c_tinytext TINYTEXT,
  c_text TEXT,
  c_mediumtext MEDIUMTEXT,
  c_longtext LONGTEXT,
  c_binary BINARY(16),
  c_varbinary VARBINARY(255),
  c_tinyblob TINYBLOB,
  c_blob BLOB,
  c_mediumblob MEDIUMBLOB,
  c_longblob LONGBLOB,
  c_enum ENUM('small', 'medium', 'large'),
  c_set SET('red', 'green', 'blue'),
  c_json JSON,
  c_geometry GEOMETRY,
  c_point POINT,
  c_linestring LINESTRING,
  c_polygon POLYGON,
  c_multipoint MULTIPOINT,
  c_multilinestring MULTILINESTRING,
  c_multipolygon MULTIPOLYGON,
  c_geometrycollection GEOMETRYCOLLECTION
) ENGINE = InnoDB;

INSERT INTO all_types VALUES (
  1,
  -1, 200, TRUE,
  -300, 60000,
  -8000000, 16000000,
  -2000000000, 4000000000,
  -9000000000000000000, 18000000000000000000,
  '12345.678901234567890123456789012345', 19.99,
  3.25, 2.718281828459045,
  b'1', b'1010101010101010101010101010101010101010101010101010101010101010',
  '2026-12-12', '13:45:30.123456', '2026-12-12 13:45:30.123456', '2026-12-12 13:45:30.123456', 2026,
  'char', 'Oʻzbekiston, Ўзбекистон, 😀', 'Binary Collation', 'café',
  'tiny text', 'text', 'medium text', 'long text',
  UNHEX('00112233445566778899AABBCCDDEEFF'), UNHEX('DEADBEEF'),
  UNHEX('01'), UNHEX('0102'), UNHEX('010203'), UNHEX('01020304'),
  'medium', 'red,blue',
  '{"name": "Noila", "tags": ["a", "b"], "n": 1}',
  ST_GeomFromText('POINT(1 2)'),
  ST_GeomFromText('POINT(3 4)'),
  ST_GeomFromText('LINESTRING(0 0, 1 1, 2 2)'),
  ST_GeomFromText('POLYGON((0 0, 4 0, 4 4, 0 4, 0 0))'),
  ST_GeomFromText('MULTIPOINT(0 0, 1 1)'),
  ST_GeomFromText('MULTILINESTRING((0 0, 1 1), (2 2, 3 3))'),
  ST_GeomFromText('MULTIPOLYGON(((0 0, 1 0, 1 1, 0 1, 0 0)))'),
  ST_GeomFromText('GEOMETRYCOLLECTION(POINT(1 1), LINESTRING(0 0, 1 1))')
), (
  2,
  -128, 255, FALSE,
  -32768, 65535,
  -8388608, 16777215,
  -2147483648, 4294967295,
  -9223372036854775808, 18446744073709551615,
  '99999999999999999999999999999999999.999999999999999999999999999999', -99999999.99,
  0, 1.7976931348623157e308,
  b'0', b'1111111111111111111111111111111111111111111111111111111111111111',
  '1000-01-01', '-838:59:59.000000', '9999-12-31 23:59:59.999999', '1970-01-01 00:00:01.000000', 2155,
  '', '', '', '',
  '', '', '', '',
  UNHEX('00000000000000000000000000000000'), '',
  '', '', '', '',
  'large', '',
  '[]',
  ST_GeomFromText('POINT(-180 -90)'),
  ST_GeomFromText('POINT(180 90)'),
  ST_GeomFromText('LINESTRING(0 0, 0 0)'),
  ST_GeomFromText('POLYGON((0 0, 1 0, 0 1, 0 0))'),
  ST_GeomFromText('MULTIPOINT(0 0)'),
  ST_GeomFromText('MULTILINESTRING((0 0, 1 1))'),
  ST_GeomFromText('MULTIPOLYGON(((0 0, 1 0, 0 1, 0 0)))'),
  ST_GeomFromText('GEOMETRYCOLLECTION(POINT(0 0))')
);

INSERT INTO all_types (id) VALUES (3);

-- Text in the languages of the UI, emoji, and the empty string next to NULL.
CREATE TABLE texts (
  id INT NOT NULL PRIMARY KEY,
  label VARCHAR(40) NOT NULL,
  value VARCHAR(255) NULL
) ENGINE = InnoDB;

INSERT INTO texts VALUES
  (1, 'uzbek_latin', 'Oʻzbekiston Respublikasi, gʻalaba, maʼno'),
  (2, 'uzbek_cyrillic', 'Ўзбекистон Республикаси, ғалаба, ҳаёт'),
  (3, 'russian', 'Привет, мир! Ёлка и щука.'),
  (4, 'emoji', '😀 🚀 👨‍👩‍👧 🇺🇿'),
  (5, 'empty', ''),
  (6, 'null', NULL),
  (7, 'special', 'tab\there, newline\nhere, quote '' and backslash \\'),
  (8, 'mixed', 'Noila: Oʻzbek, Русский, English 😀');

-- Zero and partly zero dates. The default strict SQL mode rejects them, so they are inserted with an empty
-- session SQL mode; the server's own SQL mode stays as it is.
CREATE TABLE zero_dates (
  id INT NOT NULL PRIMARY KEY,
  c_date DATE NULL,
  c_datetime DATETIME NULL,
  c_timestamp TIMESTAMP NULL DEFAULT NULL,
  c_year YEAR NULL,
  c_time TIME NULL
) ENGINE = InnoDB;

SET SESSION sql_mode = '';
INSERT INTO zero_dates VALUES
  (1, '0000-00-00', '0000-00-00 00:00:00', '0000-00-00 00:00:00', 0, '00:00:00'),
  (2, '2026-00-00', '2026-12-00 10:00:00', NULL, NULL, '838:59:59'),
  (3, NULL, NULL, NULL, NULL, NULL);
SET SESSION sql_mode = DEFAULT;

-- No primary key and no unique index. Rows 1 and 2 are the same, so a row cannot be told apart by its values.
CREATE TABLE no_primary_key (
  a INT NULL,
  b VARCHAR(20) NULL
) ENGINE = InnoDB;

INSERT INTO no_primary_key VALUES (1, 'same'), (1, 'same'), (2, NULL), (NULL, NULL);
