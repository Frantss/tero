create table invoices (
  id bigint primary key,
  email text not null,
  due_date date not null,
  paid boolean not null
);
