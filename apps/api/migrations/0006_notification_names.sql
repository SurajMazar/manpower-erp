-- Two categories were saved under names that no notification ever had.
update users set prefs = jsonb_set(prefs #- '{notifications,passports}', '{notifications,passport}', prefs #> '{notifications,passports}') where prefs #> '{notifications,passports}' is not null and prefs #> '{notifications,passport}' is null;
update users set prefs = prefs #- '{notifications,tasks}' where prefs #> '{notifications,tasks}' is not null;
