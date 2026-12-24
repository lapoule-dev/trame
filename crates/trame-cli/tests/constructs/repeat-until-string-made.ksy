# repeat-until string made
# gives z: ["z","y"]
seq:
  - {id: z, type: str, size: 1, repeat: until, repeat-until: '_ + "y" == "yy"'}
