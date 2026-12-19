/* Keep the reservation in its own archive member. Only the Rust reader
   references this symbol. The CRT uses the section bounds in fm1.ld. */
	.section .fm1_loader_id,"aw",@nobits
	.p2align 2
	.globl fm1_loader_id
	.type fm1_loader_id,@object
fm1_loader_id:
	.space 48
	.size fm1_loader_id, . - fm1_loader_id
