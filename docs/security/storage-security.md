# File storage

- Buckets must be private. The application never makes an object public and never gives out an address of the provider; files pass through the API.
- Give the key only read, write, list and delete for one bucket. Turn on encryption and versioning at the provider.
- Moving files: copy, read back, compare SHA-256, and only then allow the switch. Sources stay. A failed move can be continued.
- The folder of the local provider belongs to the service user (mode 0700) and is not served by any web server.
- Erasing a person removes the objects first and then records it. Old versions at the provider and backups follow their own periods.
