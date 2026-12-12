-- Data types that only MariaDB has, added to noila_fixture on MariaDB servers after noila_fixture.sql.
-- INET6 and UUID exist since MariaDB 10.7. INET4 (11.3) and VECTOR (11.7) are added by executable comments, so
-- MariaDB 10.11 gets the table without them.
SET NAMES utf8mb4;
USE noila_fixture;

CREATE TABLE mariadb_types (
  id INT NOT NULL PRIMARY KEY,
  c_inet6 INET6 NULL,
  c_uuid UUID NULL
  /*M!110300 , c_inet4 INET4 NULL */
  /*M!110700 , c_vector VECTOR(3) NULL */
) ENGINE = InnoDB;

INSERT INTO mariadb_types (id, c_inet6, c_uuid) VALUES
  (1, '2001:db8::1', '123e4567-e89b-12d3-a456-426614174000'),
  (2, NULL, NULL);

/*M!110300 UPDATE mariadb_types SET c_inet4 = '192.0.2.1' WHERE id = 1 */;
/*M!110700 UPDATE mariadb_types SET c_vector = VEC_FromText('[1,2,3]') WHERE id = 1 */;
