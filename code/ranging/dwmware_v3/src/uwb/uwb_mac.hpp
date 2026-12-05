#pragma once

// UWB MAC selection.
// Configure via build_flags:
//   -DUWB_MAC_SIMPLE   -> simple-tdma (anchor=initiator, tag=responder)
//   -DUWB_MAC_DYNAMIC  -> dynamic-tdma (anchor=responder, tag=initiator; roles flipped)
// Legacy compatibility: -DDYNSCHEME selects dynamic-tdma unless UWB_MAC_SIMPLE is set.

#if defined(UWB_MAC_SIMPLE)
  #define LP3K_UWB_MAC_SIMPLE 1
#elif defined(UWB_MAC_DYNAMIC) || defined(DYNSCHEME)
  #define LP3K_UWB_MAC_DYNAMIC 1
#else
  #define LP3K_UWB_MAC_SIMPLE 1
#endif
