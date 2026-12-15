-- Dev seed data (password_hash is left at its '' default)
BEGIN;

INSERT INTO users (name, email, phone, role, created_at) VALUES
('Site Admin', 'admin@example.com', '+254700000000', 'admin', NOW() - INTERVAL '100 days'),
('Mama Njeri Grocers',  'njeri@example.com',  '+254700000001', 'vendor', NOW() - INTERVAL '90 days'),
('Otieno Electronics',  'otieno@example.com', '+254700000002', 'vendor', NOW() - INTERVAL '75 days'),
('Amina Fashion House', 'amina@example.com',  '+254700000003', 'vendor', NOW() - INTERVAL '60 days'),
('Kiprop Hardware',     'kiprop@example.com', '+254700000004', 'vendor', NOW() - INTERVAL '45 days'),
('Wanjiku Books',       'wanjiku@example.com','+254700000005', 'vendor', NOW() - INTERVAL '30 days');

INSERT INTO items (vendor_id, title, description, price, availability, created_at)
SELECT u.id, s.title, s.description, s.price, s.availability, NOW() - s.days * INTERVAL '1 day'
FROM (VALUES
  ('njeri@example.com',   'Maize Flour 2kg',     'Fortified maize meal',            210,  'In Stock',     80),
  ('njeri@example.com',   'Cooking Oil 1L',      'Refined vegetable oil',           340,  'In Stock',     78),
  ('njeri@example.com',   'Kenyan Tea 500g',     'Loose leaf black tea',            280,  'Out of Stock', 70),
  ('otieno@example.com',  'USB-C Charger',       '25W fast charger',               1200,  'In Stock',     65),
  ('otieno@example.com',  'Wireless Earbuds',    'Bluetooth earbuds with case',    2500,  'In Stock',     62),
  ('otieno@example.com',  'Power Bank 20000mAh', 'Dual output power bank',         3200,  'Out of Stock', 55),
  ('amina@example.com',   'Ankara Dress',        'Handmade print dress',           3500,  'In Stock',     50),
  ('amina@example.com',   'Maasai Shuka',        'Red checked blanket',            1500,  'In Stock',     48),
  ('amina@example.com',   'Leather Sandals',     'Handcrafted beaded sandals',     1800,  'In Stock',     40),
  ('kiprop@example.com',  'Claw Hammer',         'Steel hammer with rubber grip',   650,  'In Stock',     35),
  ('kiprop@example.com',  'LED Bulb 9W',         'Energy saving bulb',              180,  'In Stock',     33),
  ('kiprop@example.com',  'Padlock 50mm',        'Brass padlock with three keys',   450,  'Out of Stock', 28),
  ('wanjiku@example.com', 'A4 Exercise Book',    '200 pages, ruled',                120,  'In Stock',     25),
  ('wanjiku@example.com', 'Scientific Calculator','Exam approved calculator',      1400,  'In Stock',     22),
  ('wanjiku@example.com', 'Geometry Set',        'Nine piece set',                  300,  'In Stock',     20)
) AS s(email, title, description, price, availability, days)
JOIN users u ON u.email = s.email AND u.role = 'vendor';

INSERT INTO users (name, email, role, created_at) VALUES
('Brian Mwangi',  'brian@example.com', 'customer',  NOW() - INTERVAL '50 days'),
('Faith Achieng', 'faith@example.com', 'customer',  NOW() - INTERVAL '44 days'),
('Kevin Kamau',   'kevin@example.com', 'customer',  NOW() - INTERVAL '39 days'),
('Mercy Chebet',  'mercy@example.com', 'customer',  NOW() - INTERVAL '31 days'),
('Hassan Ali',    'hassan@example.com', 'customer', NOW() - INTERVAL '24 days'),
('Grace Wambui',  'grace@example.com', 'customer',  NOW() - INTERVAL '21 days'),
('Dennis Ouma',   'dennis@example.com', 'customer', NOW() - INTERVAL '18 days'),
('Lilian Mutua',  'lilian@example.com', 'customer', NOW() - INTERVAL '15 days');

-- 40 sales over the last 15 days, so every item and customer predates them
WITH i AS (SELECT items.id, row_number() OVER (ORDER BY items.id) - 1 AS n
           FROM items),
     c AS (SELECT id, row_number() OVER (ORDER BY id) - 1 AS n
           FROM users WHERE role = 'customer')
INSERT INTO sales (item_id, customer_id, created_at)
SELECT i.id, c.id, NOW() - g * INTERVAL '9 hours'
FROM generate_series(0, 39) AS g
JOIN i ON i.n = (g * 7) % 15
JOIN c ON c.n = (g * 3) % 8;

COMMIT;