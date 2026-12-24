# repeat until _ struct
# gives z: [{"q":122,"pe":123},{"q":121,"pe":122},{"q":120,"pe":121}]
seq:
  - {id: z, type: sub, repeat: until, repeat-until: _.pe == 0x79}
