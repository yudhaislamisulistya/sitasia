#!/bin/sh
# Downloads clicked on the page, per file. Usage: ./clicks.sh [month or day, such as 2027-01]
docker exec sitasia-landing-sitasia-landing-1 cat /var/log/sitasia/clicks.log 2>/dev/null |
  awk -v from="$1" 'index($1, from) == 1 { n[$2]++; all++ } END { for (f in n) printf "%6d  %s\n", n[f], f | "sort -rn"; close("sort -rn"); printf "%6d  total\n", all }'
