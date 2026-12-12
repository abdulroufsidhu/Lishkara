# Battery protection

A lithium battery ages fastest when it's kept full, and when it's warm; a
laptop that stays plugged in is both, all day. Lishkara's **battery
protection** stops charging before the battery is full: at the limit the
laptop runs from the charger and the battery rests, and charging starts
again only once it has dropped a few percent.

It's UPower's charge limit, which the laptop's firmware applies, so it holds
even while the computer is off or asleep and UPower keeps it across
restarts. It works where the kernel can set the firmware's limit:
ThinkPads, many ASUS, Dell, Huawei, LG, Framework and others. The limit is
the laptop's own (75% on a ThinkPad T480s, usually 80%).

- **COSMIC:** the switch in the battery menu on the panel. COSMIC's own
  switch works only with System76's power daemon (Pop!_OS); a Lishkara patch
  (`packaging/cosmic/cosmic-applets/battery-charge-limit.patch`) adds
  UPower's, and shows the laptop's real limit.
- **Anywhere:** `lishkara-battery on`, `off`, `status`.
- **`lishkara-setup`** offers it on first login, where it's supported.

Switch it off before a day away from a charger, to leave with a full
battery.

## Heat

Charging warms a battery most near full, so the limit also keeps it cooler
while plugged in. Lishkara doesn't otherwise control charging by
temperature: the battery's own firmware stops charging when it's too hot or
too cold, on every laptop. What helps beyond that: keep the vents clear, and
use the power saver mode (the battery menu) for long sessions on battery.
