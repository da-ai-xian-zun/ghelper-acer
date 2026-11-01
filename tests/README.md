# Hardware Diagnostics

These scripts exercise Acer WMI directly and are not safe to run as an unattended test suite. Several probe scripts write hardware settings while exploring supported values.

- Review each script before running it.
- Run only on a compatible Acer laptop, with administrator privileges when required.
- Do not run fan or power-control probes during important work.
- Restore the desired fan and lighting settings after testing.

The main application does not run these scripts during build or startup.
