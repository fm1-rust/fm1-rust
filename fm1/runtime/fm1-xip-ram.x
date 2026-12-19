/* Kept so existing build flags still link. fm1.ld now places .fm1_stage, .fm1_plugins and .fm1_app itself, in the
   one SRAM region it gives every application. New code needs neither this file nor those names: use .fm1_uninit. */
