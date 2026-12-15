select id, due_date
from invoices
where paid = false and due_date < :today
